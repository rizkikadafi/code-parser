//go:build linux && amd64
// +build linux,amd64

package chunker

/*
#cgo CFLAGS: -I../../../crates/parser-c-bindings/target/include -I../../../include
#cgo LDFLAGS: -L../../../target/x86_64-unknown-linux-gnu/release -L../../../lib/linux_amd64 -Wl,-Bstatic -lparser_c_bindings -Wl,-Bdynamic
*/
import "C"
