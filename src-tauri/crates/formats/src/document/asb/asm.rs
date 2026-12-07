use serde::Serialize;

use super::model::{FuncInfo, Module};
use super::ops::{display_name, dtype_brief, is_jump, op_name};
use crate::document::asb_ops::ASB_OPS;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsmFunctionDto {
    pub index: u32,
    pub name: String,
    pub ret: String,
    pub params: u32,
    pub bytecode: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsmLineDto {
    pub index: u32,
    pub op: String,
    pub args: Vec<String>,
    pub note: Option<String>,
    /// Index of the target instruction for a jump; None when out of range or not a jump.
    pub target: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsmDto {
    pub functions: Vec<AsmFunctionDto>,
    pub selected: u32,
    pub lines: Vec<AsmLineDto>,
}

pub fn disassemble_file(bytes: &[u8], function_index: Option<usize>) -> Result<AsmDto, String> {
    Ok(super::AsbModule::parse(bytes)?.disassemble(function_index))
}

pub(crate) fn disassemble_module(module: &Module, function_index: Option<usize>) -> AsmDto {
    let mut functions = Vec::with_capacity(module.functions.len() + module.global_funcs.len());
    for (index, info) in module
        .functions
        .iter()
        .chain(module.global_funcs.iter())
        .enumerate()
    {
        functions.push(AsmFunctionDto {
            index: index as u32,
            name: info.name.clone(),
            ret: info.ret.clone(),
            params: info.params as u32,
            bytecode: info.bytecode as u32,
        });
    }

    if functions.is_empty() {
        return AsmDto {
            functions,
            selected: 0,
            lines: Vec::new(),
        };
    }

    let selected = function_index
        .unwrap_or_else(|| default_function(module))
        .min(functions.len() - 1);
    let info = if selected < module.functions.len() {
        &module.functions[selected]
    } else {
        &module.global_funcs[selected - module.functions.len()]
    };

    AsmDto {
        functions,
        selected: selected as u32,
        lines: disassemble(module, info),
    }
}

/// Pick the first function that actually carries bytecode, so the viewer never opens empty.
pub(crate) fn default_function(module: &Module) -> usize {
    module
        .functions
        .iter()
        .chain(module.global_funcs.iter())
        .position(|info| info.bytecode > 0)
        .unwrap_or(0)
}

fn disassemble(module: &Module, info: &FuncInfo) -> Vec<AsmLineDto> {
    let mut lines = Vec::with_capacity(info.ops.len());
    for (index, (op, args)) in info.ops.iter().enumerate() {
        let name = ASB_OPS
            .get(*op as usize)
            .map(|(name, _)| *name)
            .unwrap_or("???");
        let target = jump_target(index, args.first().copied().unwrap_or(0), info.ops.len());
        let note = disassembly_note(module, name, args, target);
        lines.push(AsmLineDto {
            index: index as u32,
            op: name.to_string(),
            args: args.iter().map(i64::to_string).collect(),
            note,
            target: target.map(|value| value as u32),
        });
    }
    lines
}

fn disassembly_note(
    module: &Module,
    op: &str,
    args: &[i64],
    target: Option<usize>,
) -> Option<String> {
    let first = args.first().copied().unwrap_or(-1);
    match op {
        "CALL" | "CALLSYS" | "CALLINTF" | "Thiscall1" => module
            .used_funcs
            .get(first as usize)
            .and_then(|entry| entry.as_ref())
            .map(|sig| format!("{} ({} params)", sig.name, sig.params))
            .or_else(|| Some(format!("uf[{first}]?"))),
        "ALLOC" | "FREE" | "REFCPY" | "RefCpyV" | "OBJTYPE" => {
            let mut note = module
                .used_type_ids
                .get(first as usize)
                .map(|dtype| dtype_brief(dtype))
                .unwrap_or_else(|| format!("ut[{first}]?"));
            if op == "ALLOC" && args.len() > 1 && args[1] > 0 {
                if let Some(Some(ctor)) = module.used_funcs.get((args[1] - 1) as usize) {
                    note.push_str(&format!(" ctor {}", ctor.name));
                }
            }
            Some(note)
        }
        "PGA" | "PshGPtr" | "LDG" | "PshG4" | "LdGRdR4" | "CpyGtoV4" | "CpyVtoG4" | "SetG4" => {
            if first & 1 != 0 {
                let global = (first >> 1) as usize;
                Some(
                    module
                        .used_global_props
                        .get(global)
                        .map(|(name, namespace)| {
                            if namespace.is_empty() {
                                name.clone()
                            } else {
                                format!("{namespace}::{name}")
                            }
                        })
                        .unwrap_or_else(|| format!("gp[{global}]?")),
                )
            } else {
                let string_index = (first >> 1) as usize;
                if matches!(op, "PGA" | "PshGPtr") {
                    module.strings.get(string_index).map(|text| {
                        let short: String = text.chars().take(60).collect();
                        format!("str {short:?}")
                    })
                } else {
                    Some(format!("stridx {string_index}?"))
                }
            }
        }
        "JMP" | "JZ" | "JNZ" | "JS" | "JNS" | "JP" | "JNP" | "JLowZ" | "JLowNZ" => Some(
            target
                .map(|value| format!("-> {value}"))
                .unwrap_or_else(|| "-> <out of range>".to_string()),
        ),
        "COPY" => module
            .used_type_ids
            .get(first as usize)
            .map(|dtype| dtype_brief(dtype)),
        "CALLBND" => module
            .bind_sigs
            .get(first as usize)
            .map(|(sig, target)| format!("{} from {target}", sig.name)),
        "PshC4" | "PshC8" => Some(first.to_string()),
        "SetV4" | "SetV1" | "SetV2" if args.len() > 1 => {
            Some(format!("v{} = {}", args[0], args[1]))
        }
        "ADDSi" | "LoadThisR" if args.len() >= 2 => {
            let prop = args[0] as usize;
            let type_index = args[1] as usize;
            let prop_name = module
                .used_obj_props
                .get(prop)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| format!("prop[{prop}]"));
            let type_name = module
                .used_type_ids
                .get(type_index)
                .map(|dtype| dtype_brief(dtype))
                .unwrap_or_else(|| format!("ut[{type_index}]"));
            Some(format!("{prop_name} ; {type_name}"))
        }
        "LoadRObjR" | "LoadVObjR" if args.len() >= 3 => {
            let prop = args[1] as usize;
            let type_index = args[2] as usize;
            let prop_name = module
                .used_obj_props
                .get(prop)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| format!("prop[{prop}]"));
            let type_name = module
                .used_type_ids
                .get(type_index)
                .map(|dtype| dtype_brief(dtype))
                .unwrap_or_else(|| format!("ut[{type_index}]"));
            Some(format!("{prop_name} ; {type_name}"))
        }
        _ => None,
    }
}

/// Check that every operand index lands inside its usage table, and that jumps land in range.
pub(crate) fn validate_refs(module: &Module) -> (bool, Option<String>) {
    struct Checker {
        total: usize,
        samples: Vec<String>,
    }

    impl Checker {
        fn check(&mut self, context: &str, table: &str, value: i64, len: usize) {
            if value < 0 || value as usize >= len {
                self.total += 1;
                if self.samples.len() < 8 {
                    self.samples
                        .push(format!("{context}: {table}[{value}] / {len}"));
                }
            }
        }
    }

    let mut checker = Checker {
        total: 0,
        samples: Vec::new(),
    };
    for (kind, functions) in [
        ("function", &module.functions),
        ("global", &module.global_funcs),
    ] {
        for (fi, info) in functions.iter().enumerate() {
            let context = format!("{kind}[{fi}] {}", display_name(&info.name));
            for (index, (op, args)) in info.ops.iter().enumerate() {
                let name = op_name(*op);
                let first = args.first().copied().unwrap_or(-1);
                let at = format!("{context} #{index} {name}");
                match name {
                    "CALL" | "CALLSYS" | "CALLINTF" | "Thiscall1" => {
                        checker.check(&at, "uf", first, module.used_funcs.len());
                    }
                    "CALLBND" => {
                        checker.check(&at, "bind", first, module.bind_sigs.len());
                    }
                    "PGA" | "PshGPtr" | "LDG" | "PshG4" | "LdGRdR4" | "CpyGtoV4" | "CpyVtoG4"
                    | "SetG4" => {
                        if first & 1 != 0 {
                            checker.check(&at, "gp", first >> 1, module.used_global_props.len());
                        } else {
                            checker.check(&at, "str", first >> 1, module.strings.len());
                        }
                    }
                    "ADDSi" | "LoadThisR" if args.len() >= 2 => {
                        checker.check(&at, "prop", args[0], module.used_obj_props.len());
                        checker.check(&at, "ut", args[1], module.used_type_ids.len());
                    }
                    "LoadRObjR" | "LoadVObjR" if args.len() >= 3 => {
                        checker.check(&at, "prop", args[1], module.used_obj_props.len());
                        checker.check(&at, "ut", args[2], module.used_type_ids.len());
                    }
                    _ if is_jump(name) && jump_target(index, first, info.ops.len()).is_none() => {
                        checker.total += 1;
                        if checker.samples.len() < 8 {
                            checker
                                .samples
                                .push(format!("{at}: jump target out of range"));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let ok = checker.total == 0;
    let detail = if ok {
        None
    } else {
        let mut text = checker.samples.join("; ");
        if checker.total > checker.samples.len() {
            text.push_str(&format!(
                " (+{} more)",
                checker.total - checker.samples.len()
            ));
        }
        Some(text)
    };
    (ok, detail)
}

/// Turn a relative jump operand into an absolute instruction index; None when out of range.
pub(crate) fn jump_target(index: usize, delta: i64, limit: usize) -> Option<usize> {
    let target = (index as i64).checked_add(1)?.checked_add(delta)?;
    if target < 0 || target as usize >= limit {
        None
    } else {
        Some(target as usize)
    }
}
