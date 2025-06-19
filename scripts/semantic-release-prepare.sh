#!/bin/bash
set -e

echo "🚀 Running semantic-release prepare script..."

# Get the new version from semantic-release environment variable
NEW_VERSION="${nextRelease_version}"

if [ -z "$NEW_VERSION" ]; then
    echo "❌ Error: NEW_VERSION is not set. This script should be run by semantic-release."
    exit 1
fi

echo "📝 Updating version to: $NEW_VERSION"

# Update the VERSION file
echo "$NEW_VERSION" > VERSION
echo "✅ Updated VERSION file"

# Update root Cargo.toml workspace dependencies if they exist
if [ -f "Cargo.toml" ]; then
    # Update any version references in workspace dependencies
    if grep -q "parser-core.*version.*=" Cargo.toml; then
        sed -i.bak "s/parser-core.*version.*=.*/parser-core = { path = \"crates\/parser-core\", version = \"$NEW_VERSION\" }/" Cargo.toml
        echo "✅ Updated parser-core version reference in root Cargo.toml"
    fi
fi

# Update all crate versions in the workspace
for crate_dir in crates/*/; do
    if [ -f "${crate_dir}Cargo.toml" ]; then
        crate_name=$(basename "$crate_dir")
        echo "📦 Updating $crate_name version..."
        
        # Update the version field in each Cargo.toml
        sed -i.bak "s/^version = \".*\"/version = \"$NEW_VERSION\"/" "${crate_dir}Cargo.toml"
        
        # Remove backup files
        rm -f "${crate_dir}Cargo.toml.bak"
        
        echo "✅ Updated $crate_name to version $NEW_VERSION"
    fi
done

# Update Cargo.lock to reflect new versions
echo "🔄 Updating Cargo.lock..."
cargo update --workspace
echo "✅ Updated Cargo.lock"

echo "🎉 All Cargo versions updated to $NEW_VERSION!" 