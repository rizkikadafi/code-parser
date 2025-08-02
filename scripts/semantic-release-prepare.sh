#!/bin/bash
set -e

echo "🚀 Running semantic-release prepare script..."

# Get the new version from command line argument
NEW_VERSION="$1"

if [ -z "$NEW_VERSION" ]; then
    echo "❌ Error: NEW_VERSION is not provided as first argument. This script should be run by semantic-release."
    exit 1
fi

echo "📝 Updating version to: $NEW_VERSION"

# Update the VERSION file
echo "$NEW_VERSION" > VERSION
echo "✅ Updated VERSION file"

# Copy cross-compilation artifacts to lib structure
#
# Why commit binaries instead of using GitLab packages?
# - Go's `go get` expects all dependencies in the Git repository
# - CGO directives use relative paths like `-L../../../lib/linux_amd64`
# - GitLab packages would require manual download steps, breaking zero-dependency installation
# - This follows standard practice (e.g., Kuzu DB commits binaries for Go bindings)
echo "📦 Copying cross-compilation artifacts..."

if [ -d "artifacts" ]; then
    # Create lib and include directories
    mkdir -p lib include

    # Copy binaries to lib structure
    if [ -d "artifacts/linux_amd64" ]; then
        cp -r artifacts/linux_amd64 lib/
        echo "✅ Copied Linux AMD64 binaries"
    fi

    if [ -d "artifacts/linux_arm64" ]; then
        cp -r artifacts/linux_arm64 lib/
        echo "✅ Copied Linux ARM64 binaries"
    fi

    if [ -d "artifacts/darwin_amd64" ]; then
        cp -r artifacts/darwin_amd64 lib/
        echo "✅ Copied Darwin AMD64 binaries"
    fi

    if [ -d "artifacts/darwin_arm64" ]; then
        cp -r artifacts/darwin_arm64 lib/
        echo "✅ Copied Darwin ARM64 binaries"
    fi

    # Copy header
    if [ -f "artifacts/parser-c-bindings.h" ]; then
        cp artifacts/parser-c-bindings.h include/
        echo "✅ Copied header file"
    fi

    echo "🎉 All cross-compilation artifacts copied for version $NEW_VERSION!"
else
    echo "⚠️  No artifacts directory found, skipping binary copy"
fi
