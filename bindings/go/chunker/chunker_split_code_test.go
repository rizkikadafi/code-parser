package chunker

import (
	"fmt"
	"slices"
	"testing"

	"github.com/stretchr/testify/require"
)

func TestSplitCodeChunkerForPython(t *testing.T) {
	const PYTHON_TEST_CONTENT = `from pydantic import BaseModel

__all__ = [
    "Token",
]


class Token(BaseModel):
    token: str
    expires_at: int

`
	fmt.Println("tgao go test 1")
	chunker, err := NewChunkerSplitCode(200)
	require.NoError(t, err)
	t.Cleanup(func() {
		chunker.Close()
	})

	chunker.AddFile("typing.py", PYTHON_TEST_CONTENT)

	err = chunker.ChunkFiles()
	require.NoError(t, err)
	result := slices.Collect(chunker.Chunks())

	require.Len(t, result, 1)

	chunk1 := result[0]

	require.Equal(t, PYTHON_TEST_CONTENT, chunk1.Content)
	require.Equal(t, 0, chunk1.StartByte)
	require.Equal(t, chunk1.EndByte-chunk1.StartByte, chunk1.Length)
	require.Equal(t, len(chunk1.Content), chunk1.Length)
	require.Equal(t, "python", chunk1.Language)

	chunker.Clear()

	result = slices.Collect(chunker.Chunks())
	require.Empty(t, result)

	chunker.AddFile("typing.py", PYTHON_TEST_CONTENT)

	err = chunker.ChunkFiles()
	require.NoError(t, err)

	result = slices.Collect(chunker.Chunks())
	require.Len(t, result, 1)
}

func TestSplitCodeChunkerForRust(t *testing.T) {
	const RUST_TEST_CONTENT = `//! Generic structures for representing references across languages

use crate::definitions::DefinitionInfo;
use crate::fqn::Fqn;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;

#[derive(Debug, Clone)]
pub enum ReferenceTarget<D, I, F = Fqn<String>> {
    // Reference to a definition in the same file
    Definition(DefinitionInfo<D, F>),
}
`

	const CHUNK_1 = `//! Generic structures for representing references across languages

use crate::definitions::DefinitionInfo;
use crate::fqn::Fqn;
use crate::imports::ImportedSymbolInfo;
use crate::utils::Range;`

	const CHUNK_2 = `

#[derive(Debug, Clone)]
pub enum ReferenceTarget<D, I, F = Fqn<String>> {
    // Reference to a definition in the same file
    Definition(DefinitionInfo<D, F>),
}
`

	chunker, err := NewChunkerSplitCode(200)
	require.NoError(t, err)
	t.Cleanup(func() {
		chunker.Close()
	})

	chunker.AddFile("references.rs", RUST_TEST_CONTENT)

	err = chunker.ChunkFiles()
	require.NoError(t, err)
	result := slices.Collect(chunker.Chunks())

	require.Len(t, result, 2)

	chunk1 := result[0]
	chunk2 := result[1]

	require.Equal(t, CHUNK_1, chunk1.Content)
	require.Equal(t, 0, chunk1.StartByte)
	require.Equal(t, chunk1.EndByte-chunk1.StartByte, chunk1.Length)
	require.Equal(t, len(chunk1.Content), chunk1.Length)
	require.Equal(t, "rust", chunk1.Language)

	require.Equal(t, CHUNK_2, chunk2.Content)
	require.Equal(t, 194, chunk2.StartByte)
	require.Equal(t, chunk2.EndByte-chunk2.StartByte, chunk2.Length)
	require.Equal(t, len(chunk2.Content), chunk2.Length)
	require.Equal(t, "rust", chunk2.Language)

	chunker.Clear()

	result = slices.Collect(chunker.Chunks())
	require.Empty(t, result)

	chunker.AddFile("references.rs", RUST_TEST_CONTENT)

	err = chunker.ChunkFiles()
	require.NoError(t, err)

	result = slices.Collect(chunker.Chunks())
	require.Len(t, result, 2)
}
