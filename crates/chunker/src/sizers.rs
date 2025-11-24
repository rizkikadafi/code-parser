use tokenizers::{
    NormalizedString, Normalizer, PreTokenizedString, PreTokenizer, normalizers::NFC,
    pre_tokenizers::bert::BertPreTokenizer,
};

use crate::{
    ChunkError,
    types::{Sizer, SizerFactory},
};

#[derive(Clone, Debug)]
pub struct ByteSizerFactory {
    max_chunk_size: usize,
}

impl ByteSizerFactory {
    pub fn new(max_chunk_size: usize) -> Self {
        Self { max_chunk_size }
    }
}

impl SizerFactory for ByteSizerFactory {
    fn build<'a>(&self, content: &'a str) -> Result<Box<dyn Sizer<'a> + 'a>, ChunkError> {
        Ok(Box::new(ByteSizer::new(self.max_chunk_size, content)))
    }
}

pub struct ByteSizer<'a> {
    max_chunk_size: usize,
    content: &'a str,
}

impl<'a> ByteSizer<'a> {
    pub fn new(max_chunk_size: usize, content: &'a str) -> Self {
        Self {
            max_chunk_size,
            content,
        }
    }

    /// Find the nearest character boundary at or before the given byte index
    fn find_char_boundary_before(&self, s: &str, mut byte_index: usize) -> usize {
        while byte_index > 0 && !s.is_char_boundary(byte_index) {
            byte_index -= 1;
        }
        byte_index
    }
}

impl<'a> Sizer<'a> for ByteSizer<'a> {
    fn find_end_byte(
        &self,
        _content: &str,
        start_byte: usize,
    ) -> Result<(usize, bool), ChunkError> {
        let remaining_length = self.content.len() - start_byte;

        if remaining_length <= self.max_chunk_size {
            Ok((self.content.len(), false))
        } else {
            let mut end_byte = start_byte + self.max_chunk_size;

            end_byte = self.find_char_boundary_before(self.content, end_byte);

            Ok((end_byte, true))
        }
    }
}

#[derive(Clone, Debug)]
pub struct PretokenizerSizerFactory<N, PT> {
    normalizer: N,
    pre_tokenizer: PT,
    token_limit: usize,
}

impl<N: Normalizer, PT: PreTokenizer> PretokenizerSizerFactory<N, PT> {
    pub fn new(normalizer: N, pre_tokenizer: PT, token_limit: usize) -> Self {
        Self {
            normalizer,
            pre_tokenizer,
            token_limit,
        }
    }
}

impl PretokenizerSizerFactory<NFC, BertPreTokenizer> {
    pub fn with_bert_pre(token_limit: usize) -> Self {
        let normalizer = NFC {};
        let pre_tokenizer = BertPreTokenizer {};

        PretokenizerSizerFactory::new(normalizer, pre_tokenizer, token_limit)
    }
}

impl<N: Normalizer, PT: PreTokenizer> SizerFactory for PretokenizerSizerFactory<N, PT> {
    fn build<'a>(&self, content: &'a str) -> Result<Box<dyn Sizer<'a> + 'a>, ChunkError> {
        let mut normalized = NormalizedString::from(content);
        if let Err(e) = self.normalizer.normalize(&mut normalized) {
            return Err(ChunkError::TokenizationError(e.to_string()));
        }

        let mut pretokenized = PreTokenizedString::from(normalized);
        if let Err(e) = self.pre_tokenizer.pre_tokenize(&mut pretokenized) {
            return Err(ChunkError::TokenizationError(e.to_string()));
        }

        Ok(Box::new(PretokenizerSizer {
            token_limit: self.token_limit,
            pretokenized,
        }))
    }
}

/// PretokenizerSizer finds the size of a chunk based on tokenization. The tokenizer should be setup with
/// truncation to the required chunk size limit.
#[derive(Clone, Debug)]
pub struct PretokenizerSizer {
    token_limit: usize,
    pretokenized: PreTokenizedString,
}

impl<'a> Sizer<'a> for PretokenizerSizer {
    fn find_end_byte(&self, content: &str, start_byte: usize) -> Result<(usize, bool), ChunkError> {
        let splits = self.pretokenized.get_splits(
            tokenizers::OffsetReferential::Original,
            tokenizers::OffsetType::Byte,
        );

        let start_token_idx = splits
            .iter()
            .position(|(_str, (token_start, _token_end), _tokens)| *token_start >= start_byte);

        if splits.is_empty() || start_token_idx.is_none() {
            // Failed to find any tokens, probably due to content being empty/whitespace.
            return Ok((content.len(), false));
        }

        let limit_idx = (start_token_idx.unwrap() + self.token_limit).min(splits.len()) - 1;

        let (_str, (_token_start, token_end), _tokens) = splits[limit_idx];

        if limit_idx >= splits.len() - 1 {
            // There aren't any tokens after this, so consume the rest of the content.
            return Ok((content.len(), false));
        }

        Ok((token_end, token_end < content.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_byte_sizer() {
        let content = "Hello тест мир! This is a тест.";
        let max_chunk_size = 20;
        let factory = ByteSizerFactory::new(max_chunk_size);
        let sizer = factory.build(content).unwrap();

        let (end_byte, more) = sizer.find_end_byte(content, 0).unwrap();

        assert_eq!(end_byte, 19);
        assert!(more);

        let (end_byte, more) = sizer.find_end_byte(content, end_byte).unwrap();

        assert_eq!(end_byte, 39);
        assert!(more);

        let (end_byte, more) = sizer.find_end_byte(content, end_byte).unwrap();

        assert_eq!(end_byte, content.len());
        assert!(!more);
    }

    #[test]
    fn test_pre_tokenization_sizer() {
        let content = "apple banana carrot   ";
        let factory = PretokenizerSizerFactory::with_bert_pre(2);
        let sizer = factory.build(content).unwrap();

        let (end_byte, more) = sizer.find_end_byte(content, 0).unwrap();

        assert_eq!(end_byte, 12);
        assert!(more);

        let (end_byte, more) = sizer.find_end_byte(content, end_byte).unwrap();

        assert_eq!(end_byte, content.len());
        assert!(!more);
    }
}
