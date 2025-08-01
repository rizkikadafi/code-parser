//go:build darwin && amd64
// +build darwin,amd64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include -I../../../include
#cgo LDFLAGS: -L../../../target/x86_64-apple-darwin/release -L../../../lib/darwin_amd64 -lparser_c_bindings
*/
import "C"
