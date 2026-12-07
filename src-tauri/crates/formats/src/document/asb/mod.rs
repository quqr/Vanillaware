mod asm;
mod doc;
mod model;
mod ops;
mod pseudo;
mod reader;
mod reader_module;

use crate::document::arena::DocArena;

pub use asm::{disassemble_file, AsmDto, AsmFunctionDto, AsmLineDto};
pub use pseudo::{pseudo_file, PseudoDto};
pub use reader::Reader;

use doc::build_doc;
use model::Module;

/// The result of one parse, cacheable and shareable between viewers.
pub struct AsbModule {
    module: Module,
    file_len: usize,
    parsed_end: usize,
}

impl AsbModule {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader::new(bytes);
        let module = reader.read_module()?;
        Ok(Self {
            module,
            file_len: bytes.len(),
            parsed_end: reader.pos,
        })
    }

    pub fn disassemble(&self, function_index: Option<usize>) -> AsmDto {
        asm::disassemble_module(&self.module, function_index)
    }

    pub fn pseudo(&self, function_index: Option<usize>) -> PseudoDto {
        pseudo::pseudo_module(&self.module, function_index)
    }

    pub fn into_doc(self) -> DocArena {
        build_doc(&self.module, self.file_len, self.parsed_end)
    }
}

pub fn build(bytes: &[u8]) -> Result<DocArena, String> {
    Ok(AsbModule::parse(bytes)?.into_doc())
}
