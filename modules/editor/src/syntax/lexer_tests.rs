#![allow(non_snake_case)]

use std::path::Path;

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The lines with their parts in brackets, such as `[k let] x = [v 1];`.
fn marked(file: &str, text: &str) -> String {
    let language = Language::of(Path::new(file)).unwrap();
    let mut state = State::default();
    let lines = text.split('\n').map(|line| {
        let mut marked = String::new();
        let mut end = 0;
        state = read(language, line, state, &mut |range, token| {
            let sign = match token {
                Token::Comment => 'c',
                Token::Text => 't',
                Token::Value => 'v',
                Token::Keyword => 'k',
                Token::Type => 'y',
                Token::Name => 'n',
            };
            marked.push_str(&line[end..range.start]);
            marked.push_str(&format!("[{sign} {}]", &line[range.clone()]));
            end = range.end;
        });
        marked.push_str(&line[end..]);
        marked
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[rstest]
#[case(
    "let x1 = Foo::new(1.5e-3, 0xff_u8);",
    "[k let] x1 = [y Foo]::new([v 1.5e-3], [v 0xff_u8]);"
)]
#[case("0..10", "[v 0]..[v 10]")]
#[case("a // b", "a [c // b]")]
#[case("/* a /* b */ c */ d", "[c /* a /* b */ c */] d")]
#[case("/* a /*\nb */\nc */ d", "[c /* a /*]\n[c b */]\n[c c */] d")]
#[case(r#""a\"b" c"#, r#"[t "a\"b"] c"#)]
#[case("\"a\nb\" c", "[t \"a]\n[t b\"] c")]
#[case("r#\"a\"b\"# c", "[t r#\"a\"b\"#] c")]
#[case("br\"\\\" c", "[t br\"\\\"] c")]
#[case("r##\"a\n\"# b\"## c", "[t r##\"a]\n[t \"# b\"##] c")]
#[case("'a' '\\'' '\\u{e9}' 'é'", "[t 'a'] [t '\\''] [t '\\u{e9}'] [t 'é']")]
#[case("&'a str", "&[y 'a] str")]
#[case("#[derive(Debug)] struct A;", "[n #[derive(Debug)]] [k struct] [y A];")]
#[case("#![allow(a)]", "[n #![allow(a)]]")]
#[case("for_each(true)", "for_each([v true])")]
fn read____rust____has_these_parts(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(marked("a.rs", text), expected);
}

#[rstest]
#[case("a.toml", "[a.b] # c", "[n [a.b]] [c # c]")]
#[case("a.toml", "a-b = \"c\" # d", "[n a-b] = [t \"c\"] [c # d]")]
#[case(
    "a.toml",
    "a = '''\nb = 1\n''' # c",
    "[n a] = [t ''']\n[t b = 1]\n[t '''] [c # c]"
)]
#[case("a.toml", "\"a\" = [true, 1]", "[n \"a\"] = [[v true], [v 1]]")]
#[case(
    "a.json",
    r#"{ "a": "b", "c": null }"#,
    r#"{ [n "a"]: [t "b"], [n "c"]: [v null] }"#
)]
#[case("a.yaml", "- a b: 'c'#d # e", "- [n a b]: [t 'c']#d [c # e]")]
#[case("a.py", "@a\ndef f(x): # b", "[n @a]\n[k def] f(x): [c # b]")]
#[case("a.py", "'''a\n'b' ''' + 'c'", "[t '''a]\n[t 'b' '''] + [t 'c']")]
#[case(
    "a.sh",
    "if [ \"$a\" ]; then b $# ${c} $d; fi # e",
    "[k if] [ [t \"$a\"] ]; [k then] b $# [n ${c}] [n $d]; [k fi] [c # e]"
)]
#[case(
    "a.c",
    "#include <a>\nint a = 'b';",
    "[n #include] <a>\n[k int] a = [t 'b'];"
)]
#[case("a.c", "/* a /* b */ c", "[c /* a /* b */] c")]
#[case("a.c", "\"a\\\nb\" c", "[t \"a\\]\n[t b\"] c")]
#[case("a.c", "\"a\nb", "[t \"a]\nb")]
#[case("a.ts", "const a = `b\n${c}` ;", "[k const] a = [t `b]\n[t ${c}`] ;")]
#[case("a.sql", "SELECT a from b -- c", "[k SELECT] a [k from] b [c -- c]")]
#[case("a.lua", "a --[[ b\nc ]] d -- e", "a [c --[[ b]\n[c c ]]] d [c -- e]")]
#[case(
    "a.css",
    "a { color: #fff; }\n  color: red;",
    "a { color: [n #fff]; }\n  [n color]: red;"
)]
#[case("Makefile", "a: $(b)\n\techo $@", "a: [n $(b)]\n\techo $@")]
fn read____other_languages____has_these_parts(
    #[case] file: &str,
    #[case] text: &str,
    #[case] expected: &str,
) {
    assert_eq!(marked(file, text), expected);
}

#[rstest]
#[case("# A `b`\n#c", "[n # A `b`]\n#c")]
#[case("- a `b c` d", "[k -] a [t `b c`] d")]
#[case("12. a", "[k 12.] a")]
#[case("``a`b`` c `d", "[t ``a`b``] c `d")]
#[case("[a](b) c [d] e", "[a][v (b)] c [d] e")]
#[case("> a", "[c > a]")]
#[case(
    "```rust\nlet a;\n~~~\n```\nb",
    "[t ```rust]\n[t let a;]\n[t ~~~]\n[t ```]\nb"
)]
fn read____markdown____has_these_parts(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(marked("a.md", text), expected);
}

#[rstest]
#[case(
    "<a href=\"b\">c &amp; d</a>",
    "[k <a] [n href]=[t \"b\"][k >]c [v &amp;] d[k </a][k >]"
)]
#[case("<a\n  b='c\nd' e/>f", "[k <a]\n  [n b]=[t 'c]\n[t d'] [n e][k />]f")]
#[case("<!-- a\nb --> c", "[c <!-- a]\n[c b -->] c")]
#[case("a < b & c", "a < b & c")]
#[case("<?xml version=\"1.0\"?>", "[k <?xml] [n version]=[t \"1.0\"][k ?>]")]
fn read____tags____has_these_parts(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(marked("a.html", text), expected);
}

proptest! {
    /// Whatever is in a file, the parts are in order, and begin and end between two characters.
    #[test]
    fn read____anything____is_in_order(
        lines in proptest::collection::vec("([a-zé0-9 ]|[-'\"`#/*<>&;:=.$@!?\\\\(){}_~]|\\[|\\]|r#\"|/\\*|\\*/|<!--|-->|'''|```){0,20}", 1..6),
        file in proptest::sample::select(vec![
            "a.rs", "a.toml", "a.json", "a.yaml", "a.md", "a.html", "a.py", "a.sh", "a.c", "a.ts", "a.sql",
            "a.lua", "a.css", "makefile",
        ]),
    ) {
        let language = Language::of(Path::new(file)).unwrap();
        let mut state = State::default();
        for line in &lines {
            let mut end = 0;
            state = read(language, line, state, &mut |range, _| {
                assert!(range.start >= end && range.end > range.start);
                assert!(line.get(range.clone()).is_some());
                end = range.end;
            });
        }
    }
}
