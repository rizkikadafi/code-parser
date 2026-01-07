//go:build freebsd && amd64
// +build freebsd,amd64

package chunker

/*
#cgo CFLAGS: -I/usr/local/include
#cgo LDFLAGS: -L/usr/local/lib -lparser_c_bindings
*/
import "C"
