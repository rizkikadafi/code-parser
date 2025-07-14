//go:build linux && arm64
// +build linux,arm64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include
#cgo LDFLAGS: -L../../../target/release -Wl,-Bstatic -lparser_c_bindings -Wl,-Bdynamic
*/
import "C"
