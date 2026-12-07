use serde::Serialize;

use super::asm::{default_function, jump_target};
use super::model::{FuncInfo, Module};
use super::ops::{
    bin_op, display_name, format_float, is_bin_op, is_conversion, is_imm_op, is_jump, is_neg,
    is_noise, is_pow, is_void, op_name, signed_i32, str_or_global, type_info_name,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PseudoDto {
    pub text: String,
}

pub fn pseudo_file(bytes: &[u8], function_index: Option<usize>) -> Result<PseudoDto, String> {
    Ok(super::AsbModule::parse(bytes)?.pseudo(function_index))
}

pub(crate) fn pseudo_module(module: &Module, function_index: Option<usize>) -> PseudoDto {
    let total = module.functions.len() + module.global_funcs.len();
    if total == 0 {
        return PseudoDto {
            text: String::new(),
        };
    }
    let selected = function_index
        .unwrap_or_else(|| default_function(module))
        .min(total - 1);
    let info = if selected < module.functions.len() {
        &module.functions[selected]
    } else {
        &module.global_funcs[selected - module.functions.len()]
    };
    PseudoDto {
        text: decompile(module, info),
    }
}

fn decompile(module: &Module, info: &FuncInfo) -> String {
    let mut vars = std::collections::HashMap::new();
    for (offset, name, _) in &info.var_list {
        vars.insert(
            *offset,
            if name.is_empty() {
                format!("tmp{offset}")
            } else {
                name.clone()
            },
        );
    }
    let mut params = Vec::new();
    for index in 0..info.params {
        params.push(
            vars.get(&(-(index as i64)))
                .cloned()
                .or_else(|| info.param_list.get(index).cloned())
                .unwrap_or_else(|| format!("arg{index}")),
        );
    }

    let mut leaders = vec![false; info.ops.len()];
    let mut targeted = vec![false; info.ops.len()];
    if !info.ops.is_empty() {
        leaders[0] = true;
    }
    for (index, (op, args)) in info.ops.iter().enumerate() {
        let name = op_name(*op);
        if is_jump(name) {
            if let Some(target) =
                jump_target(index, args.first().copied().unwrap_or(0), info.ops.len())
            {
                targeted[target] = true;
                leaders[target] = true;
            }
        }
        if (is_jump(name) || name == "RET") && index + 1 < info.ops.len() {
            leaders[index + 1] = true;
        }
    }

    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut retreg: Option<String> = None;
    let mut pending_cmp: Option<(String, String)> = None;

    for (index, (op, args)) in info.ops.iter().enumerate() {
        // A comparison flag never crosses a block; only unreachable dead code
        // clears the leftovers. Values at a jump target may be the merge of two
        // paths, so they must survive.
        if leaders[index] && index > 0 {
            let after_terminator = matches!(op_name(info.ops[index - 1].0), "RET" | "JMP");
            if after_terminator && !targeted[index] && !stack.is_empty() {
                out.push(format!(
                    "// L{index}: discarded stack [{}]",
                    stack.join(", ")
                ));
                stack.clear();
            }
            pending_cmp = None;
        }
        if targeted[index] {
            out.push(format!("L{index}:"));
        }
        let name = op_name(*op);
        let first = args.first().copied().unwrap_or(-1);
        let var = |offset: i64| {
            vars.get(&offset)
                .cloned()
                .unwrap_or_else(|| format!("v{offset}"))
        };

        match name {
            "PshC4" => stack.push(signed_i32(first).to_string()),
            "PshC8" => stack.push(first.to_string()),
            "PshV4" | "PshVPtr" | "PSF" | "PshV8" | "VAR" => stack.push(var(first)),
            "PGA" | "PshGPtr" | "PshG4" => stack.push(str_or_global(module, first)),
            "PshNull" => stack.push("null".to_string()),
            "PopPtr" | "PopRPtr" => {
                stack.pop();
            }
            "SwapPtr" => {
                let len = stack.len();
                if len >= 2 {
                    stack.swap(len - 1, len - 2);
                }
            }
            "ClrVPtr" => out.push(format!("{} = null;", var(first))),
            "SetV4" if args.len() == 2 => {
                out.push(format!("{} = {};", var(args[0]), signed_i32(args[1])));
            }
            "SetV8" if args.len() == 2 => {
                out.push(format!("{} = {};", var(args[0]), args[1]));
            }
            "SetV1" if args.len() == 2 => {
                out.push(format!("{} = {};", var(args[0]), args[1] & 0xFF));
            }
            "SetV2" if args.len() == 2 => {
                out.push(format!("{} = {};", var(args[0]), args[1] & 0xFFFF));
            }
            "SetG4" if args.len() == 2 => {
                out.push(format!(
                    "{} = {};",
                    str_or_global(module, args[0]),
                    signed_i32(args[1])
                ));
            }
            "CpyVtoV4" | "CpyVtoV8" if args.len() == 2 => {
                out.push(format!("{} = {};", var(args[0]), var(args[1])));
            }
            "CpyVtoR4" | "CpyVtoR8" => retreg = Some(var(first)),
            "CpyRtoV4" | "CpyRtoV8" => {
                out.push(format!(
                    "{} = {};",
                    var(first),
                    retreg.clone().unwrap_or_else(|| "ret".into())
                ));
            }
            "CpyGtoV4" | "LdGRdR4" if args.len() == 2 => {
                out.push(format!(
                    "{} = {};",
                    var(args[0]),
                    str_or_global(module, args[1])
                ));
            }
            "CpyVtoG4" if args.len() == 2 => {
                out.push(format!(
                    "{} = {};",
                    str_or_global(module, args[1]),
                    var(args[0])
                ));
            }
            _ if is_bin_op(name) && args.len() == 3 => {
                out.push(format!(
                    "{} = {} {} {};",
                    var(args[0]),
                    var(args[1]),
                    bin_op(name),
                    var(args[2])
                ));
            }
            _ if is_imm_op(name) && args.len() == 3 => {
                let imm = if name.contains('f') {
                    format_float(args[2])
                } else {
                    args[2].to_string()
                };
                out.push(format!(
                    "{} = {} {} {};",
                    var(args[0]),
                    var(args[1]),
                    bin_op(name),
                    imm
                ));
            }
            _ if is_pow(name) && args.len() == 3 => {
                out.push(format!(
                    "{} = pow({}, {});",
                    var(args[0]),
                    var(args[1]),
                    var(args[2])
                ));
            }
            _ if is_conversion(name) && !args.is_empty() => {
                let dst = var(args[0]);
                let src = if args.len() > 1 {
                    var(args[1])
                } else {
                    dst.clone()
                };
                out.push(format!("{dst} = {name}({src});"));
            }
            _ if is_neg(name) => out.push(format!("{} = -{};", var(first), var(first))),
            "INCi" | "INCf" | "INCi64" | "IncVi" | "INCu" => {
                out.push(format!("++{};", var(first)));
            }
            "DECi" | "DECf" | "DECi64" | "DecVi" | "DECu" => {
                out.push(format!("--{};", var(first)));
            }
            "CMPi" | "CMPu" | "CMPf" | "CMPd" | "CMPi64" | "CMPu64" if args.len() == 2 => {
                pending_cmp = Some((var(args[0]), var(args[1])));
            }
            "CMPIi" | "CMPIu" | "CMPIf" | "CMPIi64" | "CMPIu64" if args.len() == 2 => {
                let imm = if name == "CMPIf" {
                    format_float(args[1])
                } else {
                    args[1].to_string()
                };
                pending_cmp = Some((var(args[0]), imm));
            }
            "NOT" => out.push(format!("{} = !{};", var(first), var(first))),
            "BNOT" | "BNOT64" => out.push(format!("{} = ~{};", var(first), var(first))),
            _ if is_jump(name) => {
                let target = jump_target(index, first, info.ops.len());
                let invalid = target.is_none();
                let label = target.map(|value| format!("L{value}")).unwrap_or_else(|| {
                    format!(
                        "L{}",
                        (index as i64).saturating_add(1).saturating_add(first)
                    )
                });
                if name == "JMP" {
                    out.push(format!(
                        "{}goto {label};",
                        if invalid { "/* out of range */ " } else { "" }
                    ));
                } else {
                    let condition = match name {
                        "JZ" | "JLowZ" => pending_cmp
                            .take()
                            .map(|(left, right)| format!("{left} == {right}"))
                            .or_else(|| retreg.clone().map(|value| format!("!({value})")))
                            .unwrap_or_else(|| "cond".into()),
                        "JNZ" | "JLowNZ" => pending_cmp
                            .take()
                            .map(|(left, right)| format!("{left} != {right}"))
                            .or_else(|| retreg.clone())
                            .unwrap_or_else(|| "cond".into()),
                        "JS" | "JNS" | "JP" | "JNP" => {
                            let operator = match name {
                                "JS" => "<",
                                "JNS" => ">=",
                                "JP" => ">",
                                _ => "<=",
                            };
                            pending_cmp
                                .take()
                                .map(|(left, right)| format!("{left} {operator} {right}"))
                                .unwrap_or_else(|| "cond".into())
                        }
                        _ => "cond".into(),
                    };
                    out.push(format!(
                        "{}if ({condition}) goto {label};",
                        if invalid { "/* out of range */ " } else { "" }
                    ));
                }
            }
            "RET" => {
                if !is_void(&info.ret) && retreg.is_some() {
                    out.push(format!("return {};", retreg.clone().unwrap()));
                } else {
                    out.push("return;".into());
                }
            }
            "CALL" | "CALLSYS" | "CALLINTF" | "Thiscall1" | "CALLBND" => {
                let target = if name == "CALLBND" {
                    module.bind_sigs.get(first as usize).map(|(sig, _)| sig)
                } else {
                    module
                        .used_funcs
                        .get(first as usize)
                        .and_then(|entry| entry.as_ref())
                };
                let (call_name, param_count, ret) = match target {
                    Some(sig) => (sig.name.clone(), sig.params, sig.ret.clone()),
                    None => (format!("fn{first}?"), 0, String::new()),
                };
                let mut values = Vec::new();
                for _ in 0..param_count {
                    values.push(stack.pop().unwrap_or_else(|| "??".into()));
                }
                values.reverse();
                let call = format!("{call_name}({})", values.join(", "));
                if is_void(&ret) {
                    out.push(format!("{call};"));
                } else {
                    retreg = Some(call);
                }
            }
            "ALLOC" => {
                let type_name = module
                    .used_types
                    .get(first as usize)
                    .and_then(|info| info.as_ref())
                    .map(type_info_name)
                    .unwrap_or_else(|| "obj".into());
                out.push(format!(
                    "/* new {} */",
                    if type_name.is_empty() {
                        "<anonymous>"
                    } else {
                        &type_name
                    }
                ));
            }
            "LoadRObjR" | "LoadVObjR" if args.len() >= 3 => {
                let property = args[1] as usize;
                if let Some((_, name)) = module.used_obj_props.get(property) {
                    stack.push(name.clone());
                }
            }
            "STOREOBJ" => {
                let value = stack.pop().unwrap_or_else(|| "??".into());
                out.push(format!("{} = {};", var(first), value));
            }
            "LOADOBJ" => stack.push(var(first)),
            _ => {
                if !is_noise(name) {
                    out.push(format!("/* {name} {args:?} */"));
                }
            }
        }
    }

    while let Some(value) = stack.pop() {
        out.push(format!("// [stack leftovers] {value}"));
    }

    let mut text = String::new();
    let head_params = params.join(", ");
    text.push_str(&format!(
        "{} {}({head_params})\n",
        info.ret,
        display_name(&info.name)
    ));
    if !info.section.is_empty() {
        text.push_str(&format!(
            "    // {}:{}:{}\n",
            info.section,
            info.declared_at >> 20,
            info.declared_at & 0xFFFFF
        ));
    }
    for line in out {
        text.push_str("    ");
        text.push_str(&line);
        text.push('\n');
    }
    text
}
