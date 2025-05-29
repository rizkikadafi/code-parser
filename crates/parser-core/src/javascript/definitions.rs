use crate::javascript::javascript_ast::JavaScriptMatchKind;
use crate::rules::MatchInfo;
use ast_grep_core::{Node, StrDoc};
use ast_grep_language::SupportLang;
use std::collections::HashMap;
use std::sync::Arc;

// Import ByteRange type alias
use crate::javascript::indexing::ByteRange;
// use crate::javascript::references::assignment_tracer::Fqn;

// Import NodeIndex for use in the public function return type and tests
use crate::javascript::indexing::NodeIndex;

pub struct Fqn {
    pub parts: Arc<Vec<String>>,
}

impl Fqn {
    /// Returns the FQN as a string, joined by '::'.
    pub fn to_string(&self) -> String {
        self.parts.join("::")
    }
}


pub struct DefinitionMatch<'a> {
    pub match_info: &'a MatchInfo,
    pub fqn: Option<Fqn>,
    pub name_node: Option<Node<'a, StrDoc<SupportLang>>>,
}

/// Finds definition matches using precomputed FQN and NodeIndex maps.
pub fn find_definitions<'a>(
    matches: &'a [MatchInfo],
    node_fqn_map: &'a HashMap<ByteRange, (Node<'a, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
    node_index: &'a NodeIndex<'a>, // Accept NodeIndex struct
) -> Vec<DefinitionMatch<'a>> {
    let mut definition_results = Vec::new();

    // Process matches to create DefinitionMatch results using the precomputed FQN map
    for m in matches {
        // We still need to check the rule ID to know *if* it's a definition match
        if JavaScriptMatchKind::from_rule_id(&m.rule_id) == JavaScriptMatchKind::Definition {
            // Find the variable holding the name in the match environment
            let name_var = m
                .env
                .get("CLASS_DEF_NAME")
                .or_else(|| m.env.get("SUPERCLASS_NAME"))
                .or_else(|| m.env.get("FUNCTION_DEF_NAME"))
                .or_else(|| m.env.get("METHOD_DEF_NAME"))
                .or_else(|| m.env.get("VARIABLE_FUNC_DEF_NAME"));

            if let Some(name_info) = name_var {
                let byte_range = name_info.byte_offset; // (start, end) tuple

                // --- Use the FQN map for lookup ---
                if let Some((name_node, fqn_parts_arc)) = node_fqn_map.get(&byte_range) {
                    let fqn = Some(Fqn {
                        parts: Arc::clone(fqn_parts_arc),
                    }); // Clone Arc

                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn,
                        name_node: Some(name_node.clone()),
                    });
                } else {
                    println!(
                        "WARN: FQN not found in map for definition match at range {:?}",
                        byte_range
                    );
                    // Try getting node from the passed NodeIndex struct
                    let node_from_index = node_index.get(byte_range);
                    definition_results.push(DefinitionMatch {
                        match_info: m,
                        fqn: None,
                        name_node: node_from_index,
                    });
                }
            } else {
                // This case might indicate a definition rule matched but didn't capture the name correctly.
                println!(
                    "WARN: Definition rule '{}' matched but no name variable found.",
                    m.rule_id
                );
                definition_results.push(DefinitionMatch {
                    match_info: m,
                    fqn: None,
                    name_node: None, // Cannot determine name node
                });
            }
        }
    }

    definition_results
}

#[cfg(test)]
mod js_tests {
    use super::*;
    use crate::parser::{parse_code, SupportedLang};
    use crate::javascript::indexing::build_fqn_and_node_indices;
    use crate::javascript::javascript_ast::RULES_CONFIG;
    use crate::rules::run_rules;
    use ast_grep_config::RuleConfig;
    use ast_grep_core::AstGrep;
    use std::collections::HashSet;
    use std::fs;
    // Import NodeIndex for the test helper

    // Helper to create the fixture directory if it doesn't exist
    fn ensure_fixture_dir() {
        if !fs::metadata("src/fixtures/javascript").is_ok() {
            fs::create_dir_all("src/fixtures/javascript").expect("Failed to create fixture directory");
        }
    }

    // Helper to run analysis for tests
    // Returns owned data derived from a leaked AST ('static lifetime)
    fn run_test_analysis(
        fixture_code: &str,
        fixture_path: &str,
    ) -> (
        Vec<MatchInfo>, // Contains Node<'static> implicitly
        HashMap<ByteRange, (Node<'static, StrDoc<SupportLang>>, Arc<Vec<String>>)>,
        HashMap<ByteRange, Node<'static, StrDoc<SupportLang>>>,
    ) {
        let lang = SupportedLang::JavaScript;
        let rules: &'static Vec<RuleConfig<SupportLang>> = &*RULES_CONFIG;
        let rule_refs: Vec<&RuleConfig<SupportLang>> = rules.iter().collect();
        let grep = parse_code(fixture_code, lang);
        let leaked_grep: &'static AstGrep<StrDoc<SupportLang>> = Box::leak(Box::new(grep));

        // 1. Build indices first using the leaked grep ('static nodes)
        let (node_fqn_map, node_index_map) = build_fqn_and_node_indices(leaked_grep);

        // 2. Run rules using the leaked grep ('static matches)
        let all_matches = run_rules(leaked_grep, &rule_refs, Some(fixture_path));

        // Log the keys found in the map before returning (optional debug)
        // let mut sorted_keys: Vec<_> = node_index_map.keys().collect();
        // sorted_keys.sort();
        // println!("NodeIndex Map Keys (Sorted): {:?}", sorted_keys);

        // Return the owned maps and matches
        (all_matches, node_fqn_map, node_index_map)
    }

    #[test]
    fn javascript_test_find_definitions_basic() {
        // ensure_fixture_dir();
        let fixture_code = r#"
        // JWT Authentication Service - Complex JavaScript Test File
        'use strict';

        const crypto = require('crypto');
        const jwt = require('jsonwebtoken');
        const { promisify } = require('util');

        /**
         * Base authentication controller class
         */
        class BaseAuthController {
        constructor(config = {}) {
            this.config = {
            tokenExpiry: '1h',
            issuer: 'gitlab-auth',
            audience: 'container-registry',
            ...config
            };
            this.services = new Map();
            this._initializeServices();
        }

        // Private method to initialize services
        _initializeServices() {
            this.services.set('container_registry', new ContainerRegistryAuthService());
            this.services.set('dependency_proxy', new DependencyProxyAuthService());
            this.services.set('package_registry', new PackageRegistryAuthService());
        }

        // Abstract method - to be overridden
        authenticate() {
            throw new Error('authenticate method must be implemented by subclass');
        }

        // Static method for token validation
        static validateTokenStructure(token) {
            const parts = token.split('.');
            return parts.length === 3;
        }
        }

        /**
         * JWT Controller extending base controller
         */
        class JwtController extends BaseAuthController {
        constructor(options) {
            super(options);
            this.SERVICES = Object.freeze({
            CONTAINER_REGISTRY: 'container_registry_auth',
            DEPENDENCY_PROXY: 'dependency_proxy_auth',
            PACKAGE_REGISTRY: 'package_registry_auth'
            });
            
            // Instance variables
            this.authenticationResult = null;
            this.rawToken = null;
            this.currentUser = null;
            
            // Bind methods to preserve context
            this.auth = this.auth.bind(this);
            this.authenticateProjectOrUser = this.authenticateProjectOrUser.bind(this);
            this.renderAccessDenied = this.renderAccessDenied.bind(this);
        }

        // Main authentication endpoint
        async auth(req, res, next) {
            try {
            const serviceName = req.params.service || req.query.service;
            const service = this.services.get(serviceName);
            
            if (!service) {
                return res.status(404).json({ error: 'Service not found' });
            }

            // Authenticate user or project
            await this.authenticateProjectOrUser(req);
            
            if (this.authenticationResult?.failed) {
                return this.renderAccessDenied(res);
            }

            // Execute authentication service
            const result = await service.execute({
                project: this.authenticationResult.project,
                user: this.authUser,
                params: this.getAuthParams(req),
                abilities: this.authenticationResult.authenticationAbilities
            });

            res.status(result.httpStatus || 200).json(result);
            } catch (error) {
            this.logAuthenticationFailed(req.body?.login || 'unknown', error);
            next(error);
            }
        }

        // Private authentication logic
        async authenticateProjectOrUser(request) {
            // Initialize default authentication result
            this.authenticationResult = {
            user: null,
            project: null,
            type: 'none',
            authenticationAbilities: ['read_repository'],
            failed: false
            };

            const authHeader = request.headers.authorization;
            if (!authHeader || !authHeader.startsWith('Basic ')) {
            this.authenticationResult.failed = true;
            return;
            }

            try {
            const credentials = this.parseBasicAuth(authHeader);
            const result = await this.findForGitClient(
                credentials.username, 
                credentials.password, 
                { project: null, request }
            );

            Object.assign(this.authenticationResult, result);
            
            if (result.type === 'personal_access_token') {
                this.rawToken = credentials.password;
            }

            } catch (error) {
            if (error.name === 'MissingPersonalAccessTokenError') {
                this.authenticationResult.failed = true;
            } else {
                throw error;
            }
            }
        }

        // Helper method for parsing basic auth
        parseBasicAuth(authHeader) {
            const encoded = authHeader.slice('Basic '.length);
            const decoded = Buffer.from(encoded, 'base64').toString('utf-8');
            const [username, password] = decoded.split(':');
            return { username, password };
        }

        // Mock git client authentication
        async findForGitClient(login, password, options = {}) {
            // Simulate async authentication logic
            await new Promise(resolve => setTimeout(resolve, 100));
            
            if (password.startsWith('glpat-')) {
            return {
                user: { id: 123, username: login },
                project: options.project,
                type: 'personal_access_token',
                authenticationAbilities: ['read_repository', 'write_repository']
            };
            }
            
            if (password.startsWith('gldt-')) {
            return {
                user: null,
                project: { id: 456, name: 'test-project' },
                type: 'deploy_token',
                authenticationAbilities: ['read_repository']
            };
            }

            return {
            user: null,
            project: null,
            type: 'none',
            failed: true
            };
        }

        // Logging failed authentication attempts
        logAuthenticationFailed(login, result) {
            const logInfo = {
            message: 'JWT authentication failed',
            httpUser: login,
            remoteIp: result.request?.ip || 'unknown',
            authService: result.service,
            'authResult.type': result.type || 'unknown',
            'authResult.actorType': result.user?.constructor.name || 'none',
            timestamp: new Date().toISOString()
            };

            console.warn('Auth Failed:', JSON.stringify(logInfo, null, 2));
        }

        // Render access denied response
        renderAccessDenied(res) {
            const helpPageUrl = 'https://docs.gitlab.com/ee/user/profile/account/two_factor_authentication_troubleshooting.html';
            
            const errorResponse = {
            errors: [{
                code: 'UNAUTHORIZED',
                message: `HTTP Basic: Access denied. If a password was provided for Git authentication, ` +
                        `the password was incorrect or you're required to use a token instead of a password. ` +
                        `If a token was provided, it was either incorrect, expired, or improperly scoped. ` +
                        `See ${helpPageUrl} for more information.`
            }]
            };

            return res.status(401).json(errorResponse);
        }

        // Extract authentication parameters
        getAuthParams(request) {
            const { service, account, client_id } = request.query;
            const baseParams = { service, account, client_id };
            
            return {
            ...baseParams,
            ...this.getAdditionalParams(request)
            };
        }

        // Additional authentication parameters
        getAdditionalParams(request) {
            const additionalParams = {
            scopes: this.getScopesParam(request),
            rawToken: this.rawToken,
            deployToken: this.authenticationResult?.deployToken,
            authType: this.authenticationResult?.type
            };

            // Remove undefined values
            return Object.fromEntries(
            Object.entries(additionalParams).filter(([_, value]) => value !== undefined)
            );
        }

        // Parse scopes parameter (handles space-delimited and multiple scope params)
        getScopesParam(request) {
            const { scope } = request.query;
            if (!scope) return undefined;

            const scopes = Array.isArray(scope) ? scope : [scope];
            return scopes.flatMap(s => s.split(/\s+/)).filter(Boolean);
        }

        // Getter for authenticated user
        get authUser() {
            if (!this._memoizedAuthUser) {
            this._memoizedAuthUser = this.authenticationResult?.user || null;
            }
            return this._memoizedAuthUser;
        }

        // Admin mode bypass (arrow function)
        bypassAdminMode = async (callback) => {
            const currentSettings = require('./config/settings');
            if (!currentSettings.adminMode) {
            return await callback();
            }

            const userId = this.authUser?.id;
            if (!userId) return await callback();

            // Simulate bypassing admin mode
            console.log(`Bypassing admin mode for user ${userId}`);
            const result = await callback();
            console.log(`Admin mode bypass completed for user ${userId}`);
            
            return result;
        }
        }

        /**
         * Container Registry Authentication Service
         */
        class ContainerRegistryAuthService {
        constructor() {
            this.audience = 'harbor-registry';
            this.issuer = 'gitlab-jwt';
        }

        async execute(options) {
            const { user, project, params, abilities } = options;
            
            if (!this.hasRequiredAbilities(abilities)) {
            return { error: 'Insufficient permissions', httpStatus: 403 };
            }

            const token = await this.generateToken(user, project, params);
            
            return {
            token,
            access_token: token,
            expires_in: 3600,
            issued_at: new Date().toISOString()
            };
        }

        hasRequiredAbilities(abilities = []) {
            const required = ['read_repository'];
            return required.every(ability => abilities.includes(ability));
        }

        async generateToken(user, project, params) {
            const payload = {
            iss: this.issuer,
            aud: this.audience,
            exp: Math.floor(Date.now() / 1000) + 3600,
            iat: Math.floor(Date.now() / 1000),
            sub: user?.username || 'anonymous',
            access: this.buildAccessClaims(user, project, params)
            };

            return jwt.sign(payload, process.env.JWT_SECRET || 'secret');
        }

        buildAccessClaims(user, project, params) {
            const scopes = params.scopes || [];
            return scopes.map(scope => ({
            type: 'repository',
            name: `${project?.path || 'library'}/image`,
            actions: this.parseActions(scope)
            }));
        }

        parseActions(scope) {
            if (scope.includes('push')) return ['pull', 'push'];
            if (scope.includes('pull')) return ['pull'];
            return ['pull'];
        }
        }

        /**
         * Dependency Proxy Authentication Service  
         */
        class DependencyProxyAuthService extends ContainerRegistryAuthService {
        constructor() {
            super();
            this.audience = 'dependency-proxy';
        }

        buildAccessClaims(user, project, params) {
            return [{
            type: 'repository',
            name: `${project?.path || 'group'}/dependency_proxy/*`,
            actions: ['pull']
            }];
        }
        }

        /**
         * Package Registry Authentication Service
         */
        class PackageRegistryAuthService {
        async execute(options) {
            const { user, project, params } = options;
            
            // Different token structure for package registry
            const token = this.createPackageToken(user, project);
            
            return {
            token,
            token_type: 'Bearer',
            expires_in: 7200
            };
        }

        createPackageToken(user, project) {
            const claims = {
            user_id: user?.id,
            project_id: project?.id,
            scope: 'package:read package:write',
            exp: Date.now() + (7200 * 1000)
            };
            
            return Buffer.from(JSON.stringify(claims)).toString('base64');
        }
        }

        // Factory function for creating authentication services
        function createAuthService(type, config = {}) {
        const services = {
            jwt: () => new JwtController(config),
            container: () => new ContainerRegistryAuthService(),
            dependency: () => new DependencyProxyAuthService(),
            package: () => new PackageRegistryAuthService()
        };
        
        const factory = services[type];
        if (!factory) {
            throw new Error(`Unknown service type: ${type}`);
        }
        
        return factory();
        }

        // Utility functions (various assignment patterns)
        const tokenUtils = {
        // Object method shorthand
        validateExpiry(token) {
            try {
            const decoded = jwt.decode(token);
            return decoded.exp > Date.now() / 1000;
            } catch {
            return false;
            }
        },

        // Arrow function assignment
        extractClaims: (token) => {
            try {
            return jwt.decode(token, { complete: true });
            } catch (error) {
            console.error('Token decode error:', error);
            return null;
            }
        }
        };

        // Destructuring assignments
        const { validateExpiry, extractClaims } = tokenUtils;
        const [primaryService, fallbackService] = ['container_registry', 'dependency_proxy'];

        // Complex assignment with computed property
        const serviceConfig = {
        [primaryService]: { timeout: 5000, retries: 3 },
        [fallbackService]: { timeout: 3000, retries: 1 }
        };

        // Array destructuring with rest
        const [mainAudience, ...otherAudiences] = ['harbor-registry', 'dependency-proxy', 'package-registry'];

        // Export patterns
        module.exports = {
        JwtController,
        BaseAuthController,
        ContainerRegistryAuthService,
        DependencyProxyAuthService,
        PackageRegistryAuthService,
        createAuthService,
        tokenUtils,
        serviceConfig
        };

        // Additional exports with different patterns
        exports.VERSION = '1.0.0';
        exports.DEFAULT_CONFIG = Object.freeze({
        tokenExpiry: 3600,
        maxRetries: 3,
        supportedServices: ['container_registry', 'dependency_proxy', 'package_registry']
        });

        // Global assignments (testing various assignment types)
        global.AUTH_CONSTANTS = {
        TOKEN_TYPES: {
            PERSONAL: 'personal_access_token',
            DEPLOY: 'deploy_token',
            PROJECT: 'project_token'
        }
        };

        // Prototype extension
        String.prototype.isValidToken = function() {
        return this.startsWith('glpat-') || this.startsWith('gldt-');
        };

        // Complex nested object assignment
        const authMiddleware = {
        jwt: {
            verify: async (token, options = {}) => {
            const { secret = process.env.JWT_SECRET, ...jwtOptions } = options;
            return promisify(jwt.verify)(token, secret, jwtOptions);
            }
        },
        
        basic: {
            parse: (header) => {
            if (!header?.startsWith('Basic ')) return null;
            const encoded = header.slice(6);
            const decoded = Buffer.from(encoded, 'base64').toString();
            const [username, password] = decoded.split(':');
            return { username, password };
            }
        }
        };

        // Assignment with side effects
        let requestCounter = 0;
        const incrementCounter = () => ++requestCounter;
        const currentCount = incrementCounter();

        // Conditional assignment
        const environment = process.env.NODE_ENV || 'development';
        const isDevelopment = environment === 'development';
        const logLevel = isDevelopment ? 'debug' : 'info';

        // Assignment in try-catch
        let databaseConnection;
        try {
        databaseConnection = require('./database').connect();
        } catch (error) {
        databaseConnection = null;
        console.warn('Database connection failed, using mock data');
        }

        // Final export with computed properties
        const dynamicExports = {};
        ['Controller', 'Service', 'Middleware'].forEach(suffix => {
        dynamicExports[`create${suffix}`] = (config) => {
            return createAuthService('jwt', config);
        };
        });

        Object.assign(module.exports, dynamicExports);
        "#;
        let fixture_path = "src/fixtures/javascript/sample.js";
        fs::write(fixture_path, fixture_code).expect("Unable to write fixture file");

        // Use the helper to get owned data
        let (all_matches, node_fqn_map, node_index_map) =
            run_test_analysis(fixture_code, fixture_path);

        // Leak the owned data to get 'static references
        let leaked_matches: &'static Vec<MatchInfo> = Box::leak(Box::new(all_matches));
        let leaked_fqn_map: &'static HashMap<_, _> = Box::leak(Box::new(node_fqn_map));
        let leaked_node_index_map: &'static HashMap<_, _> = Box::leak(Box::new(node_index_map));

        // Create NodeIndex struct from the leaked map
        let node_index = crate::javascript::indexing::NodeIndex::new_ref(leaked_node_index_map);

        // Call the modified find_definitions function
        let definitions = find_definitions(leaked_matches, leaked_fqn_map, &node_index);
        println!("defns len {:?}", definitions.len());

        for de in definitions {
            println!("Found JS definition: {:?}", de.fqn.map(|f| f.to_string()));
        }

        // // --- Assertions about node_index (now using the locally created one) ---
        // assert!(
        //     node_index.get((8, 16)).is_some(),
        //     "NodeIndex should contain MyModule range (8, 16)"
        // );
        // assert!(
        //     node_index.get((25, 32)).is_some(),
        //     "NodeIndex should contain MyClass range (25, 32)"
        // );
        // assert!(
        //     node_index.get((41, 51)).is_some(),
        //     "NodeIndex should contain initialize range (41, 51)"
        // );
        // // Add check for the method name node itself within initialize
        // // Assuming initialize name node range is (41, 51) based on prior log/structure
        // let init_name_node = node_index.get((41, 51));
        // assert!(
        //     init_name_node.is_some(),
        //     "NodeIndex should contain the node for 'initialize' name"
        // );
        // if let Some(node) = init_name_node {
        //     assert_eq!(
        //         node.text(),
        //         "initialize",
        //         "Text of node at (41, 51) should be 'initialize'"
        //     );
        //     assert!(
        //         node.kind() == "identifier" || node.kind() == "method_name",
        //         "Kind should be identifier or method_name"
        //     );
        // }
        // assert!(
        //     node_index.get((265, 279)).is_some(),
        //     "NodeIndex should contain another_method range (265, 279)"
        // );
        // let module_node = node_index.get((8, 16)).unwrap();
        // assert_eq!(module_node.text(), "MyModule");
        // // --- End assertions about node_index ---

        // let mut found_fqns = std::collections::HashSet::new();
        // for def in &definitions {
        //     if let Some(fqn) = &def.fqn {
        //         let fqn_str = fqn.to_string();
        //         println!(
        //             "  - FQN: {}, Matched: '{}'",
        //             fqn_str,
        //             def.match_info.matched.lines().next().unwrap_or("").trim()
        //         );
        //         found_fqns.insert(fqn_str);
        //     } else {
        //         println!(
        //             "  - FQN: None, Matched: '{}' (Rule: {})",
        //             def.match_info.matched.lines().next().unwrap_or("").trim(),
        //             def.match_info.rule_id
        //         );
        //     }
        // }

        // let expected_fqns: HashSet<String> = [
        //     "MyModule",
        //     "MyModule::MyClass",
        //     "MyModule::MyClass::initialize",
        //     // For singleton methods defined with `def self.method_name` or `def ClassName.method_name`
        //     // within a scope, the FQN should ideally reflect that.
        //     // If the receiver is `self`, it belongs to the current scope.
        //     // If the receiver is explicit (e.g., `def MyClass.class_method`), include it.
        //     // Our current logic adds the *lexical* scope first, then the receiver if not `self`, then the method.
        //     "MyModule::MyClass::class_method", // Expecting lexical scope + method for `def self.class_method`
        //     "MyModule::MyClass::instance_method",
        //     "MyModule::NestedModule",
        //     "MyModule::NestedModule::another_method", // Expecting lexical scope + method for `def self.another_method`
        //     "top_level_method",                       // Top level methods have no scope prefix
        // ]
        // .iter()
        // .map(|s| s.to_string())
        // .collect();

        // for expected in expected_fqns.iter() {
        //     assert!(found_fqns.contains(expected), "Missing FQN: {}", expected);
        // }
        // for found in found_fqns.iter() {
        //     assert!(
        //         expected_fqns.contains(found),
        //         "Unexpected FQN found: {}",
        //         found
        //     );
        // }

        // assert_eq!(
        //     found_fqns.len(),
        //     expected_fqns.len(),
        //     "Mismatch between found ({}) and expected ({}) FQN counts",
        //     found_fqns.len(),
        //     expected_fqns.len()
        // );

        // fs::remove_file(fixture_path).expect("Unable to remove fixture file");
    }
}
