/**
 * Success return code
 */
#define CHUNKER_SUCCESS 0

/**
 * Null pointer error
 */
#define CHUNKER_ERROR_NULL_POINTER -1

/**
 * Invalid string error
 */
#define CHUNKER_ERROR_INVALID_STRING -2

/**
 * Chunking operation failed
 */
#define CHUNKER_ERROR_CHUNKING_FAILED -3

#define LANGUAGE_NONE -1

typedef struct CChunker {
  uint8_t _private[0];
} CChunker;

typedef struct CStringSlice {
  const char *ptr;
  uintptr_t len;
} CStringSlice;

typedef struct CFile {
  struct CStringSlice source_code;
  struct CStringSlice file_path;
} CFile;

typedef struct CChunkArray {
  uint8_t _private[0];
} CChunkArray;

typedef struct CChunk {
  uintptr_t start_byte;
  uintptr_t end_byte;
  uintptr_t length;
  uintptr_t start_line;
  struct CStringSlice content;
  struct CStringSlice file_path;
  struct CStringSlice language;
} CChunk;

typedef int (*CChunkYieldFunc)(const struct CChunk *item, const void *data);

/**
 * Creates a new SplitCodeChunker with fallback
 *
 * # Safety
 * This function is safe to call from C as long as the returned pointer
 * is eventually freed with `chunker_free()`.
 */
struct CChunker *chunker_new_split_code(uintptr_t max_chunk_size);

/**
 * Creates a new SizeChunker
 *
 * # Safety
 * This function is safe to call from C as long as the returned pointer
 * is eventually freed with `chunker_free()`.
 */
struct CChunker *chunker_new_size(uintptr_t max_chunk_size, uintptr_t chunk_overlap);

/**
 * Creates a new SplitCodeChunker without fallback
 *
 * # Safety
 * This function is safe to call from C as long as the returned pointer
 * is eventually freed with `chunker_free()`.
 */
struct CChunker *chunker_new_split_code_simple(uintptr_t max_chunk_size);

/**
 * Frees the chunker and associated memory
 *
 * # Safety
 * The caller must ensure that:
 * - `chunker` is a valid pointer returned from a `chunker_new_*` function
 * - `chunker` is not used after this call
 * - This function is called exactly once per chunker
 */
void chunker_free(struct CChunker *chunker);

/**
 * Chunks multiple files and appends results to the provided chunk array
 * Returns error code (CHUNKER_SUCCESS on success)
 *
 * # Safety
 * The caller must ensure that:
 * - `chunker` is a valid pointer returned from a `chunker_new_*` function
 * - `files` points to a valid array of `files_count` CFile structures
 * - `chunk_array` is a valid pointer returned from `chunker_create_chunk_array`
 * - The source code and file path data in `files` remains valid until the chunks are no longer needed
 * - All pointers are properly aligned
 */
int chunker_chunk_files(struct CChunker *chunker,
                        const struct CFile *files,
                        uintptr_t files_count,
                        struct CChunkArray *chunks,
                        struct CStringSlice *error);

/**
 * Creates a new empty chunk array
 *
 * # Safety
 * This function is safe to call from C as long as the returned pointer
 * is eventually freed with `chunker_free_chunks()`.
 */
struct CChunkArray *chunker_create_chunk_array(void);

/**
 * Clears all chunks from the array but keeps the allocated memory for reuse
 *
 * # Safety
 * The caller must ensure that `chunks` is either null or a valid pointer
 * returned from `chunker_create_chunk_array`.
 */
void chunker_clear_chunks(struct CChunkArray *chunks);

/**
 * Enumerates through chunks in a chunk array using a Go-style yield function pattern.
 *
 * This function iterates through each chunk in the provided chunk array and calls
 * the yield function for each chunk. The enumeration can be terminated early if
 * the yield function returns a non-zero value.
 *
 * # Parameters
 * - `chunks`: A mutable pointer to a CChunkArray (Vec<Chunk>) to enumerate
 * - `data`: A pointer to user data that will be passed to the yield function
 * - `yield_fn`: A function pointer that will be called for each chunk. Should return
 *   0 to continue enumeration or non-zero to stop
 *
 * # Safety
 * - `chunks` must be a valid pointer returned from `chunker_create_chunk_array` or null
 * - `yield_fn` must be a valid function pointer that doesn't store chunk data pointers
 */
void chunker_enumerate_chunks(struct CChunkArray *chunks,
                              const void *data,
                              CChunkYieldFunc yield_fn);

/**
 * Frees the chunk array and associated memory
 * Note: This does NOT free the source_code or file_path
 *
 * # Safety
 * The caller must ensure that:
 * - `chunks` is either null or a valid pointer returned from `chunker_create_chunk_array`
 * - `chunks` is not used after this call
 * - This function is called exactly once per chunk array
 */
void chunker_free_chunks(struct CChunkArray *chunks);
