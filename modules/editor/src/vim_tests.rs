#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::text::Indent;

const PAGE: usize = 5;

/// Somebody who works with the keys.
struct User {
    vim: Vim,
    text: Text,
    register: Register,
    /// What was copied to the clipboard last.
    copied: String,
    /// The other things that the commands wanted.
    wishes: Vec<Wish>,
}

impl User {
    /// `|` is before the character that the cursor is on.
    fn new(marked: &str) -> Self {
        let indent = Indent {
            width: 4,
            with_tabs: false,
        };
        let (before, after) = marked.split_once('|').unwrap();
        let mut text = Text::new(&format!("{before}{after}"), indent);
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        let line = before.matches('\n').count();
        text.set_cursor(Pos::new(line, before.len() - start));
        Self {
            vim: Vim::new(&mut text),
            text,
            register: Register::default(),
            copied: String::new(),
            wishes: Vec::new(),
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let Self {
            vim,
            text,
            register,
            ..
        } = self;
        let wish = vim.press(text, register, key, modifiers, PAGE);
        self.grant(wish);
    }

    fn grant(&mut self, wish: Option<Wish>) {
        match wish {
            Some(Wish::Copy(text)) => self.copied = text,
            wish => self.wishes.extend(wish),
        }
    }

    /// Types characters. `<Esc>`, `<Enter>`, `<Down>` and `<C-r>` are keys, as Vim writes them.
    fn types(&mut self, keys: &str) -> &mut Self {
        let mut rest = keys;
        while let Some(sign) = rest.chars().next() {
            let name = rest.strip_prefix('<').and_then(|rest| rest.split_once('>'));
            let key = name.and_then(|(name, _)| match name {
                "Esc" => Some((Key::Escape, Modifiers::NONE)),
                "Enter" => Some((Key::Enter, Modifiers::NONE)),
                "Down" => Some((Key::ArrowDown, Modifiers::NONE)),
                "BS" => Some((Key::Backspace, Modifiers::NONE)),
                _ => {
                    let key = Key::from_name(&name.strip_prefix("C-")?.to_uppercase())?;
                    Some((key, Modifiers::CTRL))
                }
            });
            if let (Some((key, modifiers)), Some((_, after))) = (key, name) {
                self.key(key, modifiers);
                rest = after;
                continue;
            }
            let Self {
                vim,
                text,
                register,
                ..
            } = self;
            let wish = vim.type_text(text, register, sign.encode_utf8(&mut [0; 4]));
            self.grant(wish);
            rest = &rest[sign.len_utf8()..];
        }
        self
    }

    fn marked(&self) -> String {
        let Pos { line, byte } = self.text.cursor();
        let mut lines = self.text.buffer().lines().to_vec();
        lines[line].insert(byte, '|');
        lines.join("\n")
    }
}

/// What is there after some keys.
fn after_keys(from: &str, keys: &str) -> String {
    User::new(from).types(keys).marked()
}

#[rstest]
#[case::to_the_end("ab|c", "ll", "ab|c")]
#[case::count("|abcdef", "3l", "abc|def")]
#[case::down_keeps_the_column("abc|d\n\nabcd", "jj", "abcd\n\nabc|d")]
#[case::down_from_the_end("|ab\nabcd", "$j", "ab\nabc|d")]
#[case::down_stops_at_the_last_line("|a\nb\n", "5j", "a\n|b\n")]
#[case::last_line("|a\nb\n  c\n", "G", "a\nb\n  |c\n")]
#[case::line_by_number("|a\nb\nc", "2G", "a\n|b\nc")]
#[case::first_line("  a\n|b", "gg", "  |a\nb")]
#[case::enter("|a\n  b", "<Enter>", "a\n  |b")]
#[case::zero_is_no_count("  ab|c", "0", "|  abc")]
#[case::ten("|0123456789ab", "10l", "0123456789|ab")]
#[case::sign_again("|a.b.c.", "f.;", "a.b|.c.")]
#[case::before_a_sign_again("|a.b.c.", "t.;", "a.|b.c.")]
#[case::sign_back("a.b.|c", "F.;,", "a.b|.c")]
#[case::arrow_after_f("|f\nb", "f<Down>", "f\n|b")]
#[case::escape_forgets("|abcdef", "3<Esc>l", "a|bcdef")]
#[case::unknown_forgets("|abcdef", "3Ql", "a|bcdef")]
fn move____each_way____leads_there(#[case] from: &str, #[case] keys: &str, #[case] to: &str) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::signs("|abcd", "2x", "|cd")]
#[case::last_sign("ab|c", "x", "a|b")]
#[case::more_than_there_are("a|bc", "9x", "|a")]
#[case::before("ab|c", "X", "a|c")]
#[case::word("|one two", "dw", "|two")]
#[case::words("|one two three", "d2w", "|three")]
#[case::both_counts("|a b c d e f g", "2d3w", "|g")]
#[case::last_word_of_a_line("one |two\nthree", "dw", "one| \nthree")]
#[case::word_back("one |two", "db", "|two")]
#[case::word_end("|one two", "de", "| two")]
#[case::line("a\n  |b\n  c", "dd", "a\n  |c")]
#[case::lines("a\n|b\nc\nd", "2dd", "a\n|d")]
#[case::last_line("a\n|b\n", "dd", "|a\n")]
#[case::last_line_without_end("a\n|b", "dd", "|a")]
#[case::only_line("|a", "dd", "|")]
#[case::down("|a\nb\nc", "dj", "|c")]
#[case::down_from_the_last("a\n|b", "dj", "a\n|b")]
#[case::to_the_end_of_the_text("a\n|b\nc", "dG", "|a")]
#[case::to_the_end_of_the_line("a|bc", "D", "|a")]
#[case::to_a_sign("|a, b", "df,", "| b")]
#[case::before_a_sign("|a, b", "dt,", "|, b")]
#[case::to_a_sign_that_is_missing("|a, b", "df;", "|a, b")]
#[case::bracket("f|(a(b)c) d", "d%", "f| d")]
#[case::bracket_back("f(a(b)c|) d", "d%", "f| d")]
#[case::paragraph("|a\nb\n\nc", "d}", "|\nc")]
#[case::part_of_a_paragraph("a|b\nc\n\nd", "d}", "|a\n\nd")]
#[case::arrow("|a\nb\nc", "d<Down>", "|c")]
#[case::not_finished("|abc", "d<Esc>l", "a|bc")]
fn delete____each_way____takes_what_vim_takes(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::here("a|b", "ix<Esc>", "a|xb")]
#[case::after("|ab", "ax<Esc>", "a|xb")]
#[case::after_the_last("a|b", "ax<Esc>", "ab|x")]
#[case::line_text("  a|b", "Ix<Esc>", "  |xab")]
#[case::line_end("|ab", "Ax<Esc>", "ab|x")]
#[case::below("  |a\nb", "ox<Esc>", "  a\n  |x\nb")]
#[case::above("  |a\nb", "Ox<Esc>", "  |x\n  a\nb")]
#[case::bracket_ends_it("|a", "ix<C-[>", "|xa")]
#[case::change_a_word("|one two", "cwx<Esc>", "|x two")]
#[case::change_one_sign_word("|a two", "cwx<Esc>", "|x two")]
#[case::change_spaces("a|  b", "cwx<Esc>", "a|xb")]
#[case::change_two_words("|a b c", "c2wx<Esc>", "|x c")]
#[case::change_a_line("  a|b\nc", "ccx<Esc>", "  |x\nc")]
#[case::change_to_the_end("a|bc", "Cx<Esc>", "a|x")]
#[case::change_in_an_empty_line("|\na", "sx<Esc>", "|x\na")]
#[case::substitute("|abc", "2sx<Esc>", "|xc")]
#[case::keys_work("|ab", "ixy<BS><Enter>", "x\n|ab")]
#[case::word_before("one |two", "i<C-w>", "|two")]
fn insert____each_place____types_there(#[case] from: &str, #[case] keys: &str, #[case] to: &str) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::signs("|abc", "xp", "b|ac")]
#[case::word_before("|one two ", "dwP", "one| two ")]
#[case::lines("|a\nb", "ddp", "b\n|a")]
#[case::lines_before("a\n|b", "ddP", "|b\na")]
#[case::lines_after_the_last("|a\n  b", "jyyp", "a\n  b\n  |b")]
#[case::twice("|ab", "yl2p", "aa|ab")]
#[case::nothing("|a", "p", "|a")]
fn put____after_delete_or_yank____has_the_text(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::replace("|abc", "rx", "|xbc")]
#[case::replace_several("|abc", "2ré", "é|éc")]
#[case::replace_more_than_there_are("a|bc", "3rx", "a|bc")]
#[case::replace_with_enter("a|bc", "r<Enter>", "a\n|c")]
#[case::switch_case("|aBc", "2~", "Ab|c")]
#[case::join("|a\n  b\nc", "J", "a| b\nc")]
#[case::join_three("|a\nb\nc", "3J", "a b| c")]
#[case::join_with_a_bracket("|f(a\n)", "J", "f(a|)")]
#[case::join_the_last("|a\n", "J", "|a\n")]
#[case::indent("|a\nb\nc", "2>>", "    |a\n    b\nc")]
#[case::unindent("        |a", "<<", "    |a")]
#[case::indent_down("|a\nb\nc", ">j", "    |a\n    b\nc")]
fn change____each_command____does_it(#[case] from: &str, #[case] keys: &str, #[case] to: &str) {
    assert_eq!(after_keys(from, keys), to);
}

#[test]
fn undo____after_insert_mode____takes_back_all_of_it() {
    let mut user = User::new("|one two");

    user.types("cwa b c<Esc>wx");
    assert_eq!(user.marked(), "a b c |wo");

    assert_eq!(user.types("u").marked(), "a b c |two");
    assert_eq!(user.types("u").marked(), "|one two");
    assert_eq!(user.types("u").marked(), "|one two");
    assert_eq!(user.types("<C-r>").marked(), "|a b c two");
    assert_eq!(user.types("2u").marked(), "|one two");
}

#[test]
fn undo____arrow_in_insert_mode____has_two_steps() {
    let mut user = User::new("|a\nb");

    user.types("ix<Down>y<Esc>u");

    assert_eq!(user.marked(), "xa\n|b");
    assert_eq!(user.types("u").marked(), "|a\nb");
}

#[test]
fn yank____lines____is_copied_and_leaves_the_cursor() {
    let mut user = User::new("one\ntw|o\nthree");

    user.types("yj");

    assert_eq!(user.copied, "two\nthree\n");
    assert_eq!(user.marked(), "one\ntw|o\nthree");
    user.types("yk");
    assert_eq!(user.marked(), "on|e\ntwo\nthree");
}

#[test]
fn delete____something____leaves_the_clipboard_alone() {
    let mut user = User::new("|one two");

    user.types("dw");

    assert_eq!(user.copied, "");
    assert_eq!(user.register.text, "one ");
}

#[test]
fn page____each_key____moves_by_a_part_of_it() {
    let lines = "a\n".repeat(20);
    let mut user = User::new(&format!("|{lines}"));
    let mut line = |keys: &str| user.types(keys).text.cursor().line;

    assert_eq!(line("<C-f>"), 4);
    assert_eq!(line("<C-d>"), 6);
    assert_eq!(line("<C-b>"), 2);
    assert_eq!(line("<C-u>"), 0);
}

#[test]
fn follow____cursor_was_moved____rests_on_a_character_and_forgets_the_command() {
    let mut user = User::new("|abc");
    user.types("2");

    user.text.set_cursor(Pos::new(0, 3));
    user.vim.follow(&mut user.text);

    assert_eq!(user.marked(), "ab|c");
    assert_eq!(user.vim.status(), "NORMAL");
}

#[test]
fn shortcuts____in_insert_mode____stay_with_the_shell() {
    let mut user = User::new("|abc");

    assert_eq!(user.vim.shortcuts().is_empty(), cfg!(target_os = "macos"));

    user.types("i");
    assert!(user.vim.shortcuts().is_empty());
}

#[rstest]
#[case::inner_word("one t|wo", "diw", "one| ")]
#[case::around_a_word("one t|wo three", "daw", "one |three")]
#[case::change_in_brackets("f(a|, b)", "ci(x<Esc>", "f(|x)")]
#[case::change_a_block("f {\n    |a\n    b\n}", "ci{x<Esc>", "f {\n    |x\n}")]
#[case::delete_a_block("f {\n    |a\n}", "di{", "f {\n|}")]
#[case::quotes("f(|\"ab\")", "di\"", "f(\"|\")")]
#[case::paragraph("a\n|b\n\nc", "dap", "|c")]
#[case::missing("a|b", "di(", "a|b")]
fn object____each_operator____works_on_it(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::signs("a|bcde", "vld", "a|de")]
#[case::back("abc|de", "vhhx", "a|e")]
#[case::to_the_end_of_the_line("a|bc\nd", "v$d", "a|d")]
#[case::to_the_last_sign("a|bc\nd", "vlld", "|a\nd")]
#[case::over_lines("a|b\ncd", "vjd", "|a")]
#[case::lines("a|b\nc\nd", "Vjd", "|d")]
#[case::lines_up("a\nb\n|c", "Vkd", "|a")]
#[case::lines_for_a_part("ab\n|cd\ne", "vD", "ab\n|e")]
#[case::change("one |two", "vecx<Esc>", "one |x")]
#[case::change_lines("  |a\n  b\nc", "Vjcx<Esc>", "  |x\nc")]
#[case::other_end("ab|cd", "vlohd", "|a")]
#[case::from_signs_to_lines("a|b\nc", "vVd", "|c")]
#[case::replace("a|bc\nde", "vjrx", "a|xx\nxx")]
#[case::upper("|abc", "vlU", "|ABc")]
#[case::lower("|ABC", "vlu", "|abC")]
#[case::join("|a\nb\nc", "VjjJ", "a b| c")]
#[case::indent_twice("|a\nb", "Vj2>", "        |a\n        b")]
#[case::object("f(a|, b)", "vi(d", "f(|)")]
#[case::paragraph("a\n|b\n\nc", "vapd", "|c")]
#[case::put_over("|one two", "yiwwviwp", "one on|e")]
#[case::put_over_gives_the_old_one("|one two", "yiwwviwp0P", "tw|oone one")]
#[case::put_lines_over("a\n|b\nc\n", "yyjVp", "a\nb\n|b\n")]
#[case::put_lines_over_the_last("a\n|b", "ggyyGVp", "a\n|a")]
#[case::put_lines_over_signs("a\nb|cd", "ggyyG$hvp", "a\nb\n|a\nd")]
#[case::ended_by_the_same_key("|abc", "vlvx", "a|c")]
#[case::ended_by_escape("|abc", "vl<Esc>x", "a|c")]
fn visual____each_command____works_on_the_selection(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    assert_eq!(after_keys(from, keys), to);
}

#[test]
fn visual____selected____can_be_seen_with_the_character_at_the_cursor() {
    let mut user = User::new("|one two");

    user.types("ve");

    assert_eq!(user.text.selected_text(), "one");
    assert_eq!(user.vim.block(&user.text), Some(Pos::new(0, 2)));
    assert_eq!(user.vim.status(), "VISUAL");
    user.types("b");
    assert_eq!(user.text.selected_text(), "o");
    user.types("V");
    assert_eq!(user.vim.status(), "VISUAL LINE");
    assert_eq!(user.text.selected_text(), "one two");
}

#[rstest]
#[case::forward((1, 4))]
#[case::back((4, 1))]
fn follow____selected_with_the_mouse____is_visual_mode(#[case] (anchor, cursor): (usize, usize)) {
    let mut user = User::new("|abcdef");

    user.text.select(Pos::new(0, anchor), Pos::new(0, cursor));
    user.vim.follow(&mut user.text);

    assert_eq!(user.vim.status(), "VISUAL");
    assert_eq!(user.text.selected_text(), "bcd");
    user.types("d");
    assert_eq!(user.marked(), "a|ef");
    // It can't be done again elsewhere.
    user.types(".");
    assert_eq!(user.marked(), "a|ef");
}

#[rstest]
#[case::delete("|a b c d", "dw..", "|d")]
#[case::insert("|a\nb", "Ax<Esc>j.", "ax\nb|x")]
#[case::change("|a b", "cwx<Esc>w.", "x |x")]
#[case::with_a_number("|a b c d", "dw2.", "|d")]
#[case::not_undo("|a b c", "dwu.", "|b c")]
#[case::not_copying("|a b c", "dwyw.", "|c")]
#[case::put("|ab", "xp.", "ba|a")]
#[case::visual("|a\nb\nc\nd", "Vjd.", "|")]
#[case::keys("|a\nb", "ix<Enter><Esc>j0.", "x\na\nx\n|b")]
#[case::nothing("|a", ".", "|a")]
fn repeat____after_each_change____does_it_again(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    assert_eq!(after_keys(from, keys), to);
}

#[rstest]
#[case::here("a|b", "3ix<Esc>", "axx|xb")]
#[case::below("|a", "2ox<Esc>", "a\nx\n|x")]
#[case::after_an_arrow("|a\nb", "3ix<Down><Esc>", "xa\n|b")]
#[case::repeated("|", "2ix<Esc>.", "xx|xx")]
fn insert____with_a_number____types_it_several_times(
    #[case] from: &str,
    #[case] keys: &str,
    #[case] to: &str,
) {
    let mut user = User::new(from);

    user.types(keys);

    assert_eq!(user.marked(), to);
}

#[rstest]
#[case::next("|one two two", "/two<Enter>", "one |two two")]
#[case::again("|one two two", "/two<Enter>n", "one two |two")]
#[case::goes_round("|one two two", "/two<Enter>nn", "one |two two")]
#[case::other_way("|one two two", "/two<Enter>N", "one two |two")]
#[case::back("one two |two", "?o<Enter>", "one tw|o two")]
#[case::back_again("one two |two", "?o<Enter>n", "|one two two")]
#[case::back_reversed("one two |two", "?o<Enter>N", "one two tw|o")]
#[case::number("|a b a b a", "/a<Enter>2n", "|a b a b a")]
#[case::same_text("|a b a", "/a<Enter>gg/<Enter>", "a b |a")]
#[case::corrected("|one two", "/tx<BS>w<Enter>", "one |two")]
#[case::cancelled("|one two", "/two<Esc>", "|one two")]
#[case::cancelled_by_backspace("|one two", "/t<BS><BS>x", "|ne two")]
#[case::missing("o|ne", "/x<Enter>", "o|ne")]
#[case::delete_up_to_it("|one two", "/two<Enter>ggdn", "|two")]
#[case::selects_up_to_it("|one two", "v/two<Enter>d", "|wo")]
#[case::same_word("|one ones one", "*", "one ones |one")]
#[case::same_word_after_the_cursor("|(one) one", "*", "(one) |one")]
#[case::same_word_back("one ones o|ne", "#", "|one ones one")]
#[case::line("|a\nb\nc", ":2<Enter>", "a\n|b\nc")]
#[case::last_line("|a\nb\nc\n", ":$<Enter>", "a\nb\n|c\n")]
fn prompt____each_line____leads_there(#[case] from: &str, #[case] keys: &str, #[case] to: &str) {
    assert_eq!(after_keys(from, keys), to);
}

#[test]
fn search____while_typing____shows_where_it_leads() {
    let mut user = User::new("|one two");

    user.types("/tw");

    assert_eq!(user.vim.status(), "/tw");
    assert_eq!(user.marked(), "one |two");
    assert_eq!(user.vim.marked(), Search::new("tw").as_ref());
    user.types("x");
    assert_eq!(user.marked(), "|one two");
    user.types("<Enter>");
    assert_eq!(user.vim.status(), "Not found");
    assert_eq!(user.vim.marked(), None);
    user.types("l");
    assert_eq!(user.vim.status(), "NORMAL");
}

#[rstest]
#[case(":w<Enter>", &[Wish::Save])]
#[case(":q<Enter>", &[Wish::Close])]
#[case(":wq<Enter>", &[Wish::SaveAndClose])]
#[case(":q!<Enter>", &[Wish::Discard])]
#[case("ZZ", &[Wish::SaveAndClose])]
#[case("ZQ", &[Wish::Discard])]
#[case(":w<Esc>", &[])]
#[case(":<Enter>", &[])]
fn line____about_the_file____is_a_wish(#[case] keys: &str, #[case] expected: &[Wish]) {
    let mut user = User::new("|one");

    user.types(keys);

    assert_eq!(user.wishes, expected);
    assert_eq!(user.vim.status(), "NORMAL");
    assert_eq!(user.marked(), "|one");
}

#[test]
fn line____unknown____says_so() {
    let mut user = User::new("|one");

    user.types(":s/a/b/<Enter>");

    assert_eq!(user.vim.status(), "Not a command: s/a/b/");
}

#[test]
fn paste____while_a_line_is_typed____goes_there() {
    let mut user = User::new("|one two");

    user.types("/");
    user.vim.paste(&mut user.text, "two\nmore");

    assert_eq!(user.vim.status(), "/two");
    user.types("<Enter>");
    assert_eq!(user.marked(), "one |two");
}

proptest! {
    /// Whatever is typed, the cursor is at a place that exists, and everything can be taken back.
    #[test]
    fn type____anything____can_be_taken_back(
        text in "[a(é \n\t漢]{0,30}",
        keys in "([0-9]|[hjklwbeWBE0$^G%{};,+-]|gg|[ftFTr][a(é]|[dcy<>][dcy<>hjklwbe$G%{}]|[dcyv][ia][w(p]|[xXDCsSYJpPu~U]|[iaIAoO]|[vV.nN*#]|[/?][a(é]{0,2}<Enter>|[/?:]|:[0-9]{1,2}<Enter>|<Esc>|<Enter>|<BS>|<C-r>|<C-d>){0,40}",
    ) {
        let mut user = User::new(&format!("|{text}"));

        user.types(&keys);

        let cursor = user.text.cursor();
        prop_assert_eq!(user.text.buffer().clamp(cursor), cursor);
        // The first one can close a line that is typed.
        user.types("<Esc><Esc>");
        let content = user.text.buffer().line(user.text.cursor().line).len();
        prop_assert!(content == 0 || user.text.cursor().byte < content);
        while user.text.undo().is_some() {}
        prop_assert_eq!(user.text.buffer().text(), text);
    }
}
