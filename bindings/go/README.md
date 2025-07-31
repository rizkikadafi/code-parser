# How to run the go test for chunker

## build the rust library

```shell
# in the root directory
cargo build --release       
```

## run the go test in go chunker folder

```
# from the root directory
cd bindings/go
go test ./...

# or run a specific test
go test -v -run TestSplitCodeChunker
```
