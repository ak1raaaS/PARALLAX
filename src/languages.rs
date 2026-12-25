use super::*;
use tree_sitter::{Language, Node, Parser};
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Level {
    Pattern,
    Syntax,
    Semantic,
    ControlFlow,
    DataFlow,
    Structure,
    Text,
}
impl Level {
    pub fn title(self) -> &'static str {
        match self {
            Self::Pattern => "PATTERN",
            Self::Syntax => "SYNTAX",
            Self::Semantic => "SEMANTIC",
            Self::ControlFlow => "CONTROL FLOW",
            Self::DataFlow => "DATA FLOW",
            Self::Structure => "STRUCTURE",
            Self::Text => "TEXT",
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct FileIr {
    pub language: String,
    #[serde(default)]
    pub imports: Vec<crate::resolve::Import>,
    #[serde(default)]
    pub flows: Vec<crate::flow::Flow>,
    #[serde(default)]
    pub exports: Vec<String>,
    #[serde(default)]
    pub default_export: Option<String>,
    pub levels: Vec<Level>,
    pub syntax_errors: usize,
    pub nodes: usize,
    pub facts: Vec<Fact>,
    #[serde(default)]
    pub def_use: Vec<(String, usize, usize)>,
}
#[derive(Serialize, Deserialize)]
pub struct Fact {
    pub role: String,
    pub syntax: String,
    pub parent: Option<usize>,
    pub start: usize,
    pub end: usize,
    pub bytes: [usize; 2],
}
impl FileIr {
    pub fn new(lang: &str, level: Level) -> Self {
        Self {
            language: lang.into(),
            levels: vec![level],
            ..Default::default()
        }
    }
    pub fn label(&self) -> String {
        format!(
            "{} · {}{}",
            self.language,
            self.levels
                .iter()
                .map(|l| l.title())
                .collect::<Vec<_>>()
                .join(" + "),
            if self.syntax_errors > 0 { " (!)" } else { "" }
        )
    }
}
pub trait LanguageAdapter: Send + Sync {
    fn tree(&self, _src: &str) -> Result<String> {
        Err("This adapter does not provide a syntax tree".into())
    }
    fn extensions(&self) -> &[&str];
    fn analyze(&self, file: usize, src: &str) -> Result<(FileIr, Vec<Symbol>)>;
}
#[derive(Default)]
pub struct Registry(Vec<Box<dyn LanguageAdapter>>);
impl Registry {
    pub fn register(&mut self, a: impl LanguageAdapter + 'static) {
        self.0.push(Box::new(a))
    }
    pub fn find(&self, ext: &str) -> Option<&dyn LanguageAdapter> {
        self.0
            .iter()
            .rev()
            .find(|a| a.extensions().contains(&ext))
            .map(|a| a.as_ref())
    }
    pub fn builtin() -> Self {
        let mut r = Self::default();
        macro_rules! add {
            ($name:expr,$ext:expr,$lang:expr) => {
                r.register(Grammar($name, $ext, || $lang.into()))
            };
        }
        add!("Rust", &["rs"], tree_sitter_rust::LANGUAGE);
        add!("Python", &["py"], tree_sitter_python::LANGUAGE);
        add!(
            "JavaScript",
            &["js", "jsx", "mjs", "cjs"],
            tree_sitter_javascript::LANGUAGE
        );
        add!(
            "TypeScript",
            &["ts", "mts", "cts"],
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT
        );
        add!("TSX", &["tsx"], tree_sitter_typescript::LANGUAGE_TSX);
        add!("C", &["c", "h"], tree_sitter_c::LANGUAGE);
        add!(
            "C++",
            &["cpp", "cc", "cxx", "hpp"],
            tree_sitter_cpp::LANGUAGE
        );
        add!("C#", &["cs"], tree_sitter_c_sharp::LANGUAGE);
        add!("Java", &["java"], tree_sitter_java::LANGUAGE);
        add!("Go", &["go"], tree_sitter_go::LANGUAGE);
        add!("Lua", &["lua"], tree_sitter_lua::LANGUAGE);
        add!("PHP", &["php"], tree_sitter_php::LANGUAGE_PHP);
        add!("Kotlin", &["kt", "kts"], tree_sitter_kotlin_ng::LANGUAGE);
        add!("Bash", &["sh", "bash"], tree_sitter_bash::LANGUAGE);
        add!(
            "PowerShell",
            &["ps1", "psm1"],
            tree_sitter_powershell::LANGUAGE
        );
        add!("HTML", &["html", "htm"], tree_sitter_html::LANGUAGE);
        add!("CSS", &["css"], tree_sitter_css::LANGUAGE);
        add!("JSON", &["json"], tree_sitter_json::LANGUAGE);
        add!("XML", &["xml"], tree_sitter_xml::LANGUAGE_XML);
        add!("YAML", &["yaml", "yml"], tree_sitter_yaml::LANGUAGE);
        r
    }
}
pub struct Grammar(
    pub &'static str,
    pub &'static [&'static str],
    pub fn() -> Language,
);
fn identifier(n: Node<'_>, src: &str) -> Option<String> {
    let mut node = n;
    for _ in 0..10 {
        if matches!(
            node.kind(),
            "identifier"
                | "type_identifier"
                | "name"
                | "word"
                | "command_name"
                | "simple_identifier"
                | "property_identifier"
                | "field_identifier"
                | "tag_name"
                | "Name"
                | "string"
                | "plain_scalar"
                | "flow_node"
                | "selectors"
                | "variable_name"
                | "bare_word"
                | "function_name"
        ) {
            return Some(src[node.byte_range()].chars().take(128).collect());
        }
        node = node
            .child_by_field_name("declarator")
            .or_else(|| node.child_by_field_name("name"))
            .or_else(|| node.named_child(0))?;
    }
    None
}
impl LanguageAdapter for Grammar {
    fn tree(&self, src: &str) -> Result<String> {
        let mut parser = Parser::new();
        parser.set_language(&(self.2)())?;
        let tree = parser.parse(src, None).ok_or("Parser failed")?;
        let mut out = String::new();
        let mut stack = vec![(tree.root_node(), 0usize)];
        while let Some((n, d)) = stack.pop() {
            if out.len() > 400000 {
                out.push_str("… truncated");
                break;
            }
            let a = n.start_position();
            let b = n.end_position();
            out += &format!(
                "{}{}  L{}:{}–{}:{}{}\n",
                "  ".repeat(d.min(40)),
                n.kind(),
                a.row + 1,
                a.column + 1,
                b.row + 1,
                b.column + 1,
                if n.is_missing() { " MISSING" } else { "" }
            );
            let mut c = n.walk();
            let kids = n.named_children(&mut c).collect::<Vec<_>>();
            stack.extend(kids.into_iter().rev().map(|k| (k, d + 1)));
        }
        Ok(out)
    }
    fn extensions(&self) -> &[&str] {
        self.1
    }
    fn analyze(&self, file: usize, src: &str) -> Result<(FileIr, Vec<Symbol>)> {
        let mut parser = Parser::new();
        parser.set_language(&(self.2)())?;
        let tree = parser.parse(src, None).ok_or("Parser failed")?;
        let mut ir = FileIr::new(self.0, Level::Syntax);
        let mut symbols: Vec<Symbol> = vec![];
        let mut stack = vec![(tree.root_node(), None::<usize>, None::<usize>)];
        while let Some((n, mut owner, mut parent)) = stack.pop() {
            ir.nodes += 1;
            if n.is_error() || n.is_missing() {
                ir.syntax_errors += 1
            }
            let k = n.kind();
            let field = |key: &str| n.child_by_field_name(key);
            let role = match k {
                "function_item"
                | "function_declaration"
                | "function_definition"
                | "method_definition"
                | "method_declaration"
                | "function_statement"
                | "constructor_declaration"
                | "local_function_statement"
                | "generator_function_declaration" => "fn",
                "variable_declarator"
                    if field("value").is_some_and(|v| {
                        matches!(v.kind(), "arrow_function" | "function_expression")
                    }) =>
                {
                    "fn"
                }
                "class_definition" | "class_declaration" | "class_specifier" => "class",
                "struct_item" | "struct_specifier" | "struct_declaration" => "struct",
                "trait_item" | "interface_declaration" => "interface",
                "enum_item" | "enum_declaration" => "enum",
                "pair" | "block_mapping_pair" | "flow_pair" | "element" | "rule_set" => "key",
                "call"
                | "call_expression"
                | "function_call"
                | "function_call_expression"
                | "method_invocation"
                | "invocation_expression"
                | "command"
                | "member_call_expression" => "call",
                "if_statement"
                | "if_expression"
                | "for_statement"
                | "while_statement"
                | "for_expression"
                | "while_expression"
                | "switch_statement"
                | "match_expression"
                | "conditional_expression"
                | "elif_clause"
                | "catch_clause" => "branch",
                "import_statement"
                | "import_declaration"
                | "use_declaration"
                | "preproc_include"
                | "import_from_statement"
                | "import_spec" => "import",
                "assignment"
                | "assignment_expression"
                | "let_declaration"
                | "variable_declarator"
                | "short_var_declaration" => "binding",
                "return_statement" | "return_expression" => "return",
                _ => "",
            };
            if !role.is_empty() {
                let start = n.start_position().row + 1;
                let end = n.end_position().row + 1;
                ir.facts.push(Fact {
                    role: role.into(),
                    syntax: k.into(),
                    parent,
                    start,
                    end,
                    bytes: [n.start_byte(), n.end_byte()],
                });
                parent = Some(ir.facts.len() - 1);
                if role == "call" {
                    if let Some(i) = owner {
                        let fun = field("function")
                            .or_else(|| field("name"))
                            .or_else(|| n.named_child(0));
                        let name = match fun {
                            Some(f)
                                if matches!(f.kind(), "attribute" | "member_expression")
                                    && f.named_child(0)
                                        .is_some_and(|o| o.kind() == "identifier") =>
                            {
                                src[f.byte_range()].to_owned()
                            }
                            Some(f)
                                if field("object").is_none()
                                    && matches!(
                                        f.kind(),
                                        "identifier"
                                            | "name"
                                            | "simple_identifier"
                                            | "word"
                                            | "command_name"
                                    ) =>
                            {
                                src[f.byte_range()].to_owned()
                            }
                            Some(f)
                                if matches!(
                                    f.kind(),
                                    "attribute"
                                        | "field_expression"
                                        | "member_expression"
                                        | "selector_expression"
                                        | "scoped_identifier"
                                ) || field("object").is_some() =>
                            {
                                format!(
                                    ".{}",
                                    f.child_by_field_name("field")
                                        .or_else(|| f.child_by_field_name("attribute"))
                                        .or_else(|| f.child_by_field_name("property"))
                                        .or_else(|| field("name"))
                                        .and_then(|v| identifier(v, src))
                                        .unwrap_or_default()
                                )
                            }
                            _ => "<dynamic>".into(),
                        };
                        symbols[i].calls.push(Call {
                            name,
                            line: start,
                            target: None,
                        });
                    }
                } else if matches!(
                    role,
                    "fn" | "class" | "struct" | "interface" | "enum" | "key"
                ) {
                    let node = field("name")
                        .or_else(|| field("key"))
                        .or_else(|| field("declarator"))
                        .or_else(|| n.named_child(0));
                    if let Some(name) = node.and_then(|v| identifier(v, src)) {
                        if role == "fn"
                            && matches!(
                                self.0,
                                "Python" | "JavaScript" | "TypeScript" | "TSX" | "Rust"
                            )
                            && !n.has_error()
                            && let Some(f) = crate::flow::function(n, src, &name)
                        {
                            if !ir.levels.contains(&Level::ControlFlow) {
                                ir.levels.push(Level::ControlFlow)
                            }
                            if !f.data.is_empty() && !ir.levels.contains(&Level::DataFlow) {
                                ir.levels.push(Level::DataFlow)
                            }
                            ir.flows.push(f);
                        }
                        if let Some(p) = n.parent().filter(|p| p.kind() == "export_statement") {
                            ir.exports.push(name.clone());
                            if src[p.start_byte()..n.start_byte()].contains("default") {
                                ir.default_export = Some(name.clone())
                            }
                        }
                        owner = Some(symbols.len());
                        symbols.push(Symbol {
                            file,
                            name,
                            kind: role.into(),
                            start,
                            end,
                            calls: vec![],
                        });
                    }
                }
            }
            let mut cursor = n.walk();
            let mut children = n
                .children(&mut cursor)
                .filter(|v| v.is_named() || v.is_missing())
                .collect::<Vec<_>>();
            while let Some(child) = children.pop() {
                stack.push((child, owner, parent))
            }
        }
        ir.imports = crate::resolve::imports(tree.root_node(), src, self.0);
        if tree.root_node().has_error() {
            ir.syntax_errors = ir.syntax_errors.max(1)
        }
        if self.0 == "Python" && ir.syntax_errors == 0 {
            let mut defs = HashMap::new();
            let root = tree.root_node();
            let mut cursor = root.walk();
            for stmt in root.named_children(&mut cursor) {
                if stmt.kind() == "comment" {
                    continue;
                }
                let Some(a) = stmt
                    .named_child(0)
                    .filter(|a| stmt.kind() == "expression_statement" && a.kind() == "assignment")
                else {
                    defs.clear();
                    continue;
                };
                let (Some(left), Some(right)) = (
                    a.child_by_field_name("left"),
                    a.child_by_field_name("right"),
                ) else {
                    defs.clear();
                    continue;
                };
                if left.kind() != "identifier"
                    || !matches!(
                        right.kind(),
                        "identifier" | "integer" | "float" | "true" | "false" | "none"
                    )
                {
                    defs.clear();
                    continue;
                }
                let name = &src[right.byte_range()];
                let line = left.start_position().row + 1;
                if let Some(&from) = defs.get(name) {
                    ir.def_use
                        .push((name.to_owned(), from, right.start_position().row + 1))
                }
                defs.insert(&src[left.byte_range()], line);
            }
            if !ir.def_use.is_empty() && !ir.levels.contains(&Level::DataFlow) {
                ir.levels.push(Level::DataFlow)
            }
        }
        Ok((ir, symbols))
    }
}
