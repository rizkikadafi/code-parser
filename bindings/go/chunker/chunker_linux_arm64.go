//go:build linux && arm64
// +build linux,arm64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include -I../../../include
#cgo LDFLAGS: -L../../../target/release -L../../../lib/linux_arm64 -Wl,-Bstatic -lparser_c_bindings -Wl,-Bdynamic
*/
import "C"
