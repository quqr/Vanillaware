use super::model::{
    FuncInfo, Module, TypeDecl, ASOBJ_ENUM, ASOBJ_SCRIPT_OBJECT, ASOBJ_SHARED, ASOBJ_TYPEDEF,
};
use super::ops::{display_name, dtype_brief, type_name};
use super::reader::Reader;

impl Reader<'_> {
    pub(crate) fn function(&mut self) -> Result<Option<FuncInfo>, String> {
        let tag = self.u8()?;
        match tag {
            0 => Ok(None),
            b'r' => {
                let _index = self.enc_int()?;
                Ok(None)
            }
            b'f' => {
                let (mut info, delegate) = self.func_signature()?;
                if delegate {
                    return Ok(Some(info));
                }
                match info.ftype {
                    1 => {
                        let bits = self.u8()?;
                        info.bits = bits;
                        if bits & 4 != 0 {
                            return Ok(Some(info));
                        }
                        info.ops = self.byte_code().map_err(|error| {
                            format!("function {}: {error}", display_name(&info.name))
                        })?;
                        info.bytecode = info.ops.len();
                        info.var_space = self.enc_int()?;
                        if bits & 8 != 0 {
                            let count = self.take_count("object variable")?;
                            for _ in 0..count {
                                self.type_info()?;
                                self.enc_int()?;
                            }
                            if count > 0 {
                                self.enc_int()?;
                            }
                            let count = self.take_count("object variable type")?;
                            for _ in 0..count.saturating_mul(3) {
                                self.enc_int()?;
                            }
                        }
                        if bits & 16 != 0 {
                            let count = self.take_count("jump table")?;
                            for _ in 0..count.saturating_mul(2) {
                                self.enc_int()?;
                            }
                        }
                        if !self.strip_debug {
                            info.lines = self.take_count("line")?;
                            for _ in 0..info.lines {
                                self.enc_int()?;
                            }
                            let sections = self.take_count("section")?;
                            for index in 0..sections {
                                if index % 2 == 0 {
                                    self.enc_int()?;
                                } else {
                                    self.string()?;
                                }
                            }
                            let var_count = self.take_count("local variable")?;
                            for _ in 0..var_count {
                                let _stack_pos = self.enc_int()?;
                                let offset = self.enc_int()?;
                                let name = self.string()?;
                                let dtype = self.data_type()?;
                                info.var_list.push((offset, name, dtype_brief(&dtype)));
                            }
                            info.vars = info.var_list.len();
                            info.section = self.string()?;
                            info.declared_at = self.enc_int()?;
                            let param_count = self.take_count("parameter name")?;
                            for _ in 0..param_count {
                                info.param_list.push(self.string()?);
                            }
                            info.param_names = info.param_list.len();
                        }
                    }
                    2 | 3 => {
                        info.vft_index = self.enc_int()?;
                    }
                    4 => {
                        self.u8()?;
                    }
                    _ => {}
                }
                Ok(Some(info))
            }
            other => Err(format!("function tag {other:?} at {:#x}", self.pos - 1)),
        }
    }

    fn type_declaration(&mut self, decl: &mut TypeDecl, phase: u8) -> Result<(), String> {
        if phase == 1 {
            decl.name = self.string()?;
            decl.size = self.enc_int()?;
            decl.flags = self.u32()?;
            decl.namespace = self.string()?;
            if decl.flags & ASOBJ_SHARED != 0 {
                decl.external = self.u8()? == b'e';
            }
            return Ok(());
        }

        if decl.flags & ASOBJ_SHARED != 0 && decl.external {
            return Ok(());
        }

        if phase == 2 {
            if decl.flags & ASOBJ_ENUM != 0 {
                let count = self.take_count("enum value")?;
                for _ in 0..count {
                    let name = self.string()?;
                    let raw = self.u32()? as i32;
                    decl.values.push((name, (raw >> 24) as i64));
                }
            } else if decl.flags & ASOBJ_TYPEDEF != 0 {
                decl.alias = self.enc_int()?;
            } else {
                decl.derived = type_name(&self.type_info()?);
                let interfaces = self.take_count("interface")?;
                for _ in 0..interfaces {
                    self.type_info()?;
                    if !decl.interface {
                        self.enc_int()?;
                    }
                }
                if !decl.interface {
                    decl.has_destructor = self.function()?.is_some();
                    decl.ctors = self.take_count("constructor")?;
                    for _ in 0..decl.ctors {
                        self.function()?;
                        self.function()?;
                    }
                }
                decl.methods = self.take_count("method")?;
                for _ in 0..decl.methods {
                    self.function()?;
                }
                decl.vft = self.take_count("virtual method")?;
                for _ in 0..decl.vft {
                    self.function()?;
                }
            }
        } else if phase == 3 {
            let count = self.take_count("property")?;
            decl.props = count;
            for _ in 0..count {
                self.string()?;
                self.data_type()?;
                self.enc_int()?;
            }
        }
        Ok(())
    }

    pub(crate) fn read_module(&mut self) -> Result<Module, String> {
        let mut module = Module {
            strip_debug: self.enc_int()? != 0,
            ..Default::default()
        };
        self.strip_debug = module.strip_debug;

        let enum_count = self.take_count("enum")?;
        for _ in 0..enum_count {
            let mut decl = TypeDecl::default();
            self.type_declaration(&mut decl, 1)?;
            self.type_declaration(&mut decl, 2)?;
            module.enums.push(decl);
        }

        let class_count = self.take_count("class")?;
        for _ in 0..class_count {
            let mut decl = TypeDecl::default();
            self.type_declaration(&mut decl, 1)?;
            decl.interface = decl.flags & ASOBJ_SCRIPT_OBJECT != 0 && decl.size == 0;
            module.classes.push(decl);
        }

        module.funcdefs = self.take_count("funcdef")?;
        for _ in 0..module.funcdefs {
            self.function()?;
        }

        for decl in &mut module.classes {
            if decl.interface {
                self.type_declaration(decl, 2)?;
            }
        }
        for decl in &mut module.classes {
            if !decl.interface {
                self.type_declaration(decl, 2)?;
            }
        }
        for decl in &mut module.classes {
            if !decl.interface {
                self.type_declaration(decl, 3)?;
            }
        }

        let typedef_count = self.take_count("typedef")?;
        for _ in 0..typedef_count {
            let mut decl = TypeDecl::default();
            self.type_declaration(&mut decl, 1)?;
            self.type_declaration(&mut decl, 2)?;
            module.typedefs.push(decl);
        }

        let global_count = self.take_count("global")?;
        for _ in 0..global_count {
            let name = self.string()?;
            let namespace = self.string()?;
            let dtype = self.data_type()?;
            self.function()?;
            module
                .globals
                .push((name, format!("{namespace} {}", dtype_brief(&dtype))));
        }

        let function_count = self.take_count("function")?;
        for index in 0..function_count {
            let info = self
                .function()
                .map_err(|error| format!("function[{index}]: {error}"))?;
            if let Some(info) = info {
                module.functions.push(info);
            }
        }
        let global_func_count = self.take_count("global function")?;
        for index in 0..global_func_count {
            let info = self
                .function()
                .map_err(|error| format!("global function[{index}]: {error}"))?;
            if let Some(info) = info {
                module.global_funcs.push(info);
            }
        }

        let bind_count = self.take_count("bind")?;
        for _ in 0..bind_count {
            let (info, _) = self.func_signature()?;
            let target = self.string()?;
            module.binds.push((info.name.clone(), target.clone()));
            module.bind_sigs.push((info, target));
        }

        let used_types = self.take_count("used type")?;
        for _ in 0..used_types {
            module.used_types.push(self.type_info()?);
        }
        let used_type_ids = self.take_count("used type id")?;
        for _ in 0..used_type_ids {
            module.used_type_ids.push(self.data_type()?);
        }
        let used_funcs = self.take_count("used function")?;
        for _ in 0..used_funcs {
            let tag = self.u8()?;
            if tag == b'n' {
                module.used_funcs.push(None);
            } else {
                module.used_funcs.push(Some(self.func_signature()?.0));
            }
        }
        let used_global_props = self.take_count("used global property")?;
        for _ in 0..used_global_props {
            let name = self.string()?;
            let namespace = self.string()?;
            self.data_type()?;
            self.u8()?;
            module.used_global_props.push((name, namespace));
        }
        let string_count = self.take_count("string")?;
        for _ in 0..string_count {
            module.strings.push(self.string()?);
        }
        let used_obj_props = self.take_count("used object property")?;
        for _ in 0..used_obj_props {
            let owner = self.type_info()?;
            let name = self.string()?;
            module.used_obj_props.push((owner, name));
        }

        Ok(module)
    }
}
