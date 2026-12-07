use super::model::{DataType, TypeInfo};
use crate::document::asb_ops::ASB_OPS;

pub(crate) fn op_name(op: u8) -> &'static str {
    ASB_OPS
        .get(op as usize)
        .map(|(name, _)| *name)
        .unwrap_or("???")
}

pub(crate) fn is_jump(name: &str) -> bool {
    matches!(
        name,
        "JMP" | "JZ" | "JNZ" | "JS" | "JNS" | "JP" | "JNP" | "JLowZ" | "JLowNZ"
    )
}

pub(crate) fn is_bin_op(name: &str) -> bool {
    matches!(
        name,
        "ADDi"
            | "SUBi"
            | "MULi"
            | "DIVi"
            | "MODi"
            | "ADDi64"
            | "SUBi64"
            | "MULi64"
            | "DIVi64"
            | "MODi64"
            | "ADDf"
            | "SUBf"
            | "MULf"
            | "DIVf"
            | "MODf"
            | "ADDd"
            | "SUBd"
            | "MULd"
            | "DIVd"
            | "MODd"
            | "ADDu"
            | "SUBu"
            | "MULu"
            | "DIVu"
            | "MODu"
            | "ADDu64"
            | "SUBu64"
            | "MULu64"
            | "DIVu64"
            | "MODu64"
            | "BAND"
            | "BOR"
            | "BXOR"
            | "BSLL"
            | "BSRL"
            | "BSRA"
            | "BAND64"
            | "BOR64"
            | "BXOR64"
            | "BSLL64"
            | "BSRL64"
            | "BSRA64"
    )
}

pub(crate) fn is_imm_op(name: &str) -> bool {
    matches!(
        name,
        "ADDIi"
            | "SUBIi"
            | "MULIi"
            | "ADDIf"
            | "SUBIf"
            | "MULIf"
            | "ADDIi64"
            | "SUBIi64"
            | "MULIi64"
    )
}

pub(crate) fn bin_op(name: &str) -> &'static str {
    match name {
        "ADDi" | "ADDi64" | "ADDf" | "ADDd" | "ADDu" | "ADDu64" | "ADDIf" | "ADDIi" | "ADDIi64" => {
            "+"
        }
        "SUBi" | "SUBi64" | "SUBf" | "SUBd" | "SUBu" | "SUBu64" | "SUBIf" | "SUBIi" | "SUBIi64" => {
            "-"
        }
        "MULi" | "MULi64" | "MULf" | "MULd" | "MULu" | "MULu64" | "MULIf" | "MULIi" | "MULIi64" => {
            "*"
        }
        "DIVi" | "DIVi64" | "DIVf" | "DIVd" | "DIVu" | "DIVu64" => "/",
        "MODi" | "MODi64" | "MODf" | "MODd" | "MODu" | "MODu64" => "%",
        "BAND" | "BAND64" => "&",
        "BOR" | "BOR64" => "|",
        "BXOR" | "BXOR64" => "^",
        "BSLL" | "BSLL64" => "<<",
        "BSRL" | "BSRL64" => ">>",
        "BSRA" | "BSRA64" => ">>",
        _ => "?",
    }
}

pub(crate) fn is_pow(name: &str) -> bool {
    matches!(
        name,
        "POWi" | "POWu" | "POWf" | "POWd" | "POWdi" | "POWi64" | "POWu64"
    )
}

pub(crate) fn is_conversion(name: &str) -> bool {
    matches!(
        name,
        "iTOf"
            | "fTOi"
            | "uTOf"
            | "fTOu"
            | "sbTOi"
            | "swTOi"
            | "ubTOi"
            | "uwTOi"
            | "iTOb"
            | "iTOw"
            | "Cast"
            | "dTOi"
            | "dTOu"
            | "dTOf"
            | "iTOd"
            | "uTOd"
            | "fTOd"
            | "i64TOi"
            | "uTOi64"
            | "iTOi64"
            | "fTOi64"
            | "dTOi64"
            | "fTOu64"
            | "dTOu64"
            | "i64TOf"
            | "u64TOf"
            | "i64TOd"
            | "u64TOd"
    )
}

pub(crate) fn is_neg(name: &str) -> bool {
    matches!(name, "NEGi" | "NEGf" | "NEGd" | "NEGi64")
}

pub(crate) fn is_noise(name: &str) -> bool {
    matches!(
        name,
        "SUSPEND"
            | "ChkRefS"
            | "ChkNullV"
            | "CHKREF"
            | "ClrVPtr"
            | "SwapPtr"
            | "PopPtr"
            | "PshNull"
            | "RDSPtr"
            | "PshRPtr"
            | "PopRPtr"
            | "GETOBJ"
            | "GETOBJREF"
            | "GETREF"
            | "JitEntry"
            | "AllocMem"
            | "SetListSize"
            | "PshListElmnt"
            | "SetListType"
            | "JMPP"
            | "ObjInfo"
            | "TYPEID"
            | "Cast"
            | "CmpPtr"
            | "LOADOBJ"
            | "STOREOBJ"
            | "REFCPY"
            | "RefCpyV"
            | "FREE"
            | "COPY"
            | "WRTV1"
            | "WRTV2"
            | "WRTV4"
            | "WRTV8"
            | "RDR1"
            | "RDR2"
            | "RDR4"
            | "RDR8"
            | "LDG"
            | "LDV"
            | "PSF"
            | "VAR"
            | "PshV8"
            | "VARDECL"
    )
}

pub(crate) fn str_or_global(module: &super::model::Module, value: i64) -> String {
    if value & 1 != 0 {
        let index = (value >> 1) as usize;
        return module
            .used_global_props
            .get(index)
            .map(|(name, namespace)| {
                if namespace.is_empty() {
                    name.clone()
                } else {
                    format!("{namespace}::{name}")
                }
            })
            .unwrap_or_else(|| format!("global{index}"));
    }
    let index = (value >> 1) as usize;
    module
        .strings
        .get(index)
        .map(|text| format!("\"{text}\""))
        .unwrap_or_else(|| format!("str{index}"))
}

pub(crate) fn signed_i32(value: i64) -> i32 {
    (value & 0xFFFF_FFFF) as u32 as i32
}

pub(crate) fn format_float(value: i64) -> String {
    let raw = (value & 0xFFFF_FFFF) as u32;
    format!("{:?}", f32::from_bits(raw))
}

pub(crate) fn display_name(name: &str) -> &str {
    if name.is_empty() {
        "<anonymous>"
    } else {
        name
    }
}

pub(crate) fn is_void(ret: &str) -> bool {
    let base = ret.split('@').next().unwrap_or(ret).trim();
    base == "void" || base == "?"
}

fn tt_name(token: i64) -> &'static str {
    match token {
        65 => "bool",
        68 => "int",
        69 => "int8",
        70 => "int16",
        71 => "int64",
        75 => "uint",
        76 => "uint8",
        77 => "uint16",
        78 => "uint64",
        79 => "float",
        80 => "void",
        92 => "double",
        _ => "?",
    }
}

pub(crate) fn dtype_brief(dtype: &DataType) -> String {
    let base = match &dtype.type_info {
        Some(TypeInfo::Object { name, .. })
        | Some(TypeInfo::Subtype(name))
        | Some(TypeInfo::Template { name, .. })
        | Some(TypeInfo::Funcdef { name, .. }) => name.clone(),
        Some(TypeInfo::List(_)) => "list".to_string(),
        None => tt_name(dtype.token).to_string(),
    };
    let mut text = base;
    if dtype.bits & 0x01 != 0 {
        text.push('@');
    }
    if dtype.bits & 0x08 != 0 {
        text = format!("const {text}");
    }
    if dtype.bits & 0x04 != 0 {
        text.push('&');
    }
    text
}

pub(crate) fn type_name(info: &Option<TypeInfo>) -> String {
    info.as_ref().map(type_info_name).unwrap_or_default()
}

pub(crate) fn type_info_name(info: &TypeInfo) -> String {
    match info {
        TypeInfo::List(_) => "list".into(),
        TypeInfo::Template { name, .. }
        | TypeInfo::Subtype(name)
        | TypeInfo::Object { name, .. }
        | TypeInfo::Funcdef { name, .. } => name.clone(),
    }
}
