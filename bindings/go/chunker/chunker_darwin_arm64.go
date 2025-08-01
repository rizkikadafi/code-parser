//go:build darwin && arm64
// +build darwin,arm64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include -I../../../include
#cgo LDFLAGS: -L../../../target/release -L../../../lib/darwin_arm64 -lparser_c_bindings
*/
import "C"
