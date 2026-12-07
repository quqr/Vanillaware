use std::sync::Arc;

pub(crate) const ASOBJ_SCRIPT_OBJECT: u32 = 1 << 21;
pub(crate) const ASOBJ_SHARED: u32 = 1 << 22;
pub(crate) const ASOBJ_ENUM: u32 = 1 << 26;
pub(crate) const ASOBJ_TYPEDEF: u32 = 1 << 28;
pub(crate) const TT_IDENTIFIER: i64 = 5;
pub(crate) const MAX_ITEMS: u32 = 2048;

#[derive(Clone, Debug)]
pub(crate) struct DataType {
    pub(crate) token: i64,
    pub(crate) type_info: Option<TypeInfo>,
    pub(crate) bits: u8,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum TypeInfo {
    List(Box<Option<TypeInfo>>),
    Template {
        name: String,
        namespace: String,
        subs: Vec<TemplateSub>,
    },
    Subtype(String),
    Object {
        name: String,
        namespace: String,
    },
    Funcdef {
        name: String,
        parent: Box<Option<TypeInfo>>,
    },
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum TemplateSub {
    Sub(Arc<DataType>),
    Tok(i64),
}

#[derive(Debug, Default)]
pub(crate) struct TypeDecl {
    pub(crate) name: String,
    pub(crate) size: i64,
    pub(crate) flags: u32,
    pub(crate) namespace: String,
    pub(crate) external: bool,
    pub(crate) values: Vec<(String, i64)>,
    pub(crate) alias: i64,
    pub(crate) derived: String,
    pub(crate) interface: bool,
    pub(crate) props: usize,
    pub(crate) methods: usize,
    pub(crate) ctors: usize,
    pub(crate) vft: usize,
    pub(crate) has_destructor: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FuncInfo {
    pub(crate) name: String,
    pub(crate) ret: String,
    pub(crate) params: usize,
    pub(crate) ftype: i64,
    pub(crate) bits: u8,
    pub(crate) bytecode: usize,
    pub(crate) var_space: i64,
    pub(crate) section: String,
    pub(crate) declared_at: i64,
    pub(crate) lines: usize,
    pub(crate) vars: usize,
    pub(crate) param_names: usize,
    pub(crate) vft_index: i64,
    pub(crate) ops: Vec<(u8, Vec<i64>)>,
    pub(crate) var_list: Vec<(i64, String, String)>,
    pub(crate) param_list: Vec<String>,
}

#[derive(Debug, Default)]
#[allow(dead_code)]
pub(crate) struct Module {
    pub(crate) strip_debug: bool,
    pub(crate) enums: Vec<TypeDecl>,
    pub(crate) classes: Vec<TypeDecl>,
    pub(crate) typedefs: Vec<TypeDecl>,
    pub(crate) globals: Vec<(String, String)>,
    pub(crate) functions: Vec<FuncInfo>,
    pub(crate) global_funcs: Vec<FuncInfo>,
    pub(crate) binds: Vec<(String, String)>,
    pub(crate) strings: Vec<String>,
    pub(crate) funcdefs: usize,
    pub(crate) bind_sigs: Vec<(FuncInfo, String)>,
    pub(crate) used_funcs: Vec<Option<FuncInfo>>,
    pub(crate) used_types: Vec<Option<TypeInfo>>,
    pub(crate) used_type_ids: Vec<Arc<DataType>>,
    pub(crate) used_global_props: Vec<(String, String)>,
    pub(crate) used_obj_props: Vec<(Option<TypeInfo>, String)>,
}
