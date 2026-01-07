//go:build freebsd && arm64
// +build freebsd,arm64

package chunker

/*
#cgo CFLAGS: -I/usr/local/include
#cgo LDFLAGS: -L/usr/local/lib -lparser_c_bindings
*/
import "C"
