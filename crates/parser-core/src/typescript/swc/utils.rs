use swc_common::{Globals, Mark, GLOBALS};
use swc_ecma_ast::Module;
use swc_ecma_transforms_base::resolver;
use swc_ecma_visit::{VisitMutWith};
use super::super::types::TypeScriptSwcAst;

/// Generic function that applies SWC resolver and then runs a custom extraction function
/// 
/// # Type Parameters
/// * `T` - The type of result returned by the extraction function
/// 
/// # Parameters
/// * `ast` - The TypeScript SWC AST to process
/// * `extractor_fn` - A closure that takes the resolved module, unresolved_mark, top_level_mark 
///   and returns the extracted result of type T
pub fn apply_swc_resolver<T, F>(ast: &TypeScriptSwcAst, extractor_fn: F) -> T
where
    F: FnOnce(&Module, Mark, Mark) -> T,
{
    let globals = Globals::new();
    GLOBALS.set(&globals, || {
        // Clone the module for resolver transformation
        let mut module = ast.module.clone();
        
        // Apply SWC resolver to get proper syntax contexts for identifiers
        let unresolved_mark = Mark::new();
        let top_level_mark = Mark::new();
        let mut resolver_pass = resolver(unresolved_mark, top_level_mark, true);
        module.visit_mut_with(&mut resolver_pass);
        
        // Call the extractor function with the resolved module and marks
        extractor_fn(&module, unresolved_mark, top_level_mark)
    })
}
