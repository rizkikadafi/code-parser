//go:build darwin && arm64
// +build darwin,arm64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include
#cgo LDFLAGS: -L../../../target/release -lparser_c_bindings
*/
import "C"
