use super::asm::validate_refs;
use super::model::{FuncInfo, Module, TypeDecl, MAX_ITEMS};
use crate::document::arena::{Builder, DocArena, DocMark};

pub(crate) fn build_doc(module: &Module, file_len: usize, parsed_end: usize) -> DocArena {
    let eof = parsed_end == file_len;

    let mut builder = Builder::new();
    let root = builder.root("ASB");
    builder.field(root, "size", file_len.to_string());
    builder.field(root, "parsedEnd", format!("0x{parsed_end:x}"));
    builder.field(root, "stripDebug", module.strip_debug.to_string());
    builder.field(root, "enums", module.enums.len().to_string());
    builder.field(root, "classes", module.classes.len().to_string());
    builder.field(root, "funcdefs", module.funcdefs.to_string());
    builder.field(root, "typedefs", module.typedefs.len().to_string());
    builder.field(root, "globals", module.globals.len().to_string());
    builder.field(root, "functions", module.functions.len().to_string());
    builder.field(root, "globalFuncs", module.global_funcs.len().to_string());
    builder.field(root, "binds", module.binds.len().to_string());
    builder.field(root, "strings", module.strings.len().to_string());

    builder.check(
        "asb.eof",
        "modules consume the file exactly",
        eof,
        Some(format!("{parsed_end:#x} vs {file_len:#x}")),
    );
    if !eof {
        builder.mark(root, DocMark::Error);
    }

    let (refs_ok, refs_detail) = validate_refs(module);
    builder.check(
        "asb.refs",
        "opcode operands reference existing tables",
        refs_ok,
        refs_detail,
    );

    build_enums(&mut builder, root, &module.enums);
    build_classes(&mut builder, root, &module.classes);
    build_typedefs(&mut builder, root, &module.typedefs);
    build_globals(&mut builder, root, &module.globals);

    let functions = builder.array(
        root,
        Some("functions"),
        format!("Functions ({})", module.functions.len()),
    );
    for (index, info) in module.functions.iter().enumerate().take(MAX_ITEMS as usize) {
        build_function(&mut builder, functions, index, info);
    }
    let global_funcs = builder.array(
        root,
        Some("globalFuncs"),
        format!("GlobalFuncs ({})", module.global_funcs.len()),
    );
    for (index, info) in module
        .global_funcs
        .iter()
        .enumerate()
        .take(MAX_ITEMS as usize)
    {
        build_function(&mut builder, global_funcs, index, info);
    }
    if module.functions.len() > MAX_ITEMS as usize || module.global_funcs.len() > MAX_ITEMS as usize
    {
        builder.truncate();
        builder.warn(format!(
            "document tree lists the first {} of {} functions / {} global functions; the asm viewer still shows all",
            MAX_ITEMS,
            module.functions.len(),
            module.global_funcs.len()
        ));
    }

    let binds = builder.array(
        root,
        Some("binds"),
        format!("Binds ({})", module.binds.len()),
    );
    for (index, (name, target)) in module.binds.iter().enumerate().take(256) {
        let key = index.to_string();
        let node = builder.group(binds, Some(&key), name);
        builder.field(node, "module", target);
    }

    let strings = builder.array(
        root,
        Some("strings"),
        format!("Strings ({})", module.strings.len()),
    );
    for (index, text) in module.strings.iter().enumerate().take(512) {
        let key = format!("s{index}");
        builder.text(strings, &key, format!("string[{index}]"), text, None);
    }

    builder.finish()
}

fn build_enums(builder: &mut Builder, root: u32, enums: &[TypeDecl]) {
    let array = builder.array(root, Some("enumList"), format!("Enums ({})", enums.len()));
    for (index, decl) in enums.iter().enumerate().take(512) {
        let key = index.to_string();
        let name = if decl.name.is_empty() {
            "enum"
        } else {
            decl.name.as_str()
        };
        let node = builder.group(array, Some(key.as_str()), name);
        builder.field(node, "values", decl.values.len().to_string());
        builder.field(node, "namespace", decl.namespace.as_str());
        for (value_index, (name, value)) in decl.values.iter().enumerate().take(32) {
            let key = format!("v{value_index}");
            builder.field(node, &key, format!("{name} = {value}"));
        }
    }
}

fn build_classes(builder: &mut Builder, root: u32, classes: &[TypeDecl]) {
    let array = builder.array(
        root,
        Some("classList"),
        format!("Classes ({})", classes.len()),
    );
    for (index, decl) in classes.iter().enumerate().take(512) {
        let key = index.to_string();
        let name = if decl.name.is_empty() {
            "class"
        } else {
            decl.name.as_str()
        };
        let node = builder.group(array, Some(key.as_str()), name);
        builder.field(node, "interface", decl.interface.to_string());
        builder.field(node, "size", decl.size.to_string());
        builder.field(node, "flags", format!("0x{:x}", decl.flags));
        if !decl.derived.is_empty() {
            builder.field(node, "derivedFrom", decl.derived.as_str());
        }
        builder.field(node, "props", decl.props.to_string());
        builder.field(node, "methods", decl.methods.to_string());
        builder.field(node, "ctors", decl.ctors.to_string());
        builder.field(node, "vft", decl.vft.to_string());
        builder.field(node, "destructor", decl.has_destructor.to_string());
    }
}

fn build_typedefs(builder: &mut Builder, root: u32, typedefs: &[TypeDecl]) {
    let array = builder.array(
        root,
        Some("typedefs"),
        format!("Typedefs ({})", typedefs.len()),
    );
    for (index, decl) in typedefs.iter().enumerate().take(256) {
        let key = index.to_string();
        let name = if decl.name.is_empty() {
            "typedef"
        } else {
            decl.name.as_str()
        };
        let node = builder.group(array, Some(key.as_str()), name);
        builder.field(node, "aliasToken", decl.alias.to_string());
    }
}

fn build_globals(builder: &mut Builder, root: u32, globals: &[(String, String)]) {
    let array = builder.array(
        root,
        Some("globals"),
        format!("Globals ({})", globals.len()),
    );
    for (index, (name, type_text)) in globals.iter().enumerate().take(512) {
        let key = index.to_string();
        builder.field(array, &key, format!("{name} : {type_text}"));
    }
}

fn build_function(builder: &mut Builder, parent: u32, index: usize, info: &FuncInfo) {
    let key = index.to_string();
    let name = if info.name.is_empty() {
        format!("function[{index}]")
    } else {
        info.name.clone()
    };
    let node = builder.group(parent, Some(key.as_str()), name);
    builder.field(node, "bits", info.bits.to_string());
    builder.field(node, "ret", info.ret.as_str());
    builder.field(node, "params", info.params.to_string());
    builder.field(node, "ftype", info.ftype.to_string());
    builder.field(node, "bytecode", info.bytecode.to_string());
    builder.field(node, "varSpace", info.var_space.to_string());
    if !info.section.is_empty() {
        builder.field(node, "section", info.section.as_str());
        builder.field(
            node,
            "declaredAt",
            format!("{}:{}", info.declared_at >> 20, info.declared_at & 0xFFFFF),
        );
    }
    builder.field(node, "vars", info.vars.to_string());
    builder.field(node, "lines", info.lines.to_string());
    builder.field(node, "paramNames", info.param_names.to_string());
    if info.vft_index != 0 {
        builder.field(node, "vftIndex", info.vft_index.to_string());
    }
}
