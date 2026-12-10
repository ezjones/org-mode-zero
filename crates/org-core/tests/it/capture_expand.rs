use org_core::*;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 };

fn ctx() -> Ctx {
    Ctx {
        now: NOW,
        initial: String::new(),
        annotation: String::new(),
        clipboard: String::new(),
        file_name: String::new(),
        file_path: String::new(),
        user: String::new(),
        answers: vec![],
        new_id: String::new(),
    }
}

#[test]
fn expand_basics() {
    let mut c = ctx();
    c.initial = "sel".into();
    c.annotation = "[[file:~/a.org::*H]]".into();
    c.file_name = "a.org".into();
    c.file_path = "/home/user/org/a.org".into();
    c.user = "user".into();
    let e = expand("A%?B %U|%u|%T|%t|%<%H:%M>|%i|%a|%f|%F|%n|%%", &c);
    assert_eq!(
        e.text,
        "AB [2026-11-21 Sat 14:03]|[2026-11-21 Sat]|<2026-11-21 Sat 14:03>|<2026-11-21 Sat>|14:03|sel|[[file:~/a.org::*H]]|a.org|/home/user/org/a.org|user|%"
    );
    assert_eq!(e.caret, 1);
    assert!(e.unsupported.is_empty() && e.prompts.is_empty());
    let f = expand("%<%Y-%m-%d %a %A %b %B %e %j %y %F %T %% %Q>", &c);
    assert_eq!(f.text, "2026-11-21 Sat Saturday Nov November 21 325 26 2026-11-21 14:03:00 % %Q");
    assert_eq!(expand("%<%e>", &Ctx { now: Stamp { day: 5, ..NOW }, ..ctx() }).text, " 5");
}

#[test]
fn expand_user_template() {
    let e = expand("* %?%i\n", &ctx());
    assert_eq!(e.text, "* \n");
    assert_eq!(e.caret, 2);
    let mut c = ctx();
    c.initial = "x".into();
    let e = expand("* %?%i\n", &c);
    assert_eq!((e.text.as_str(), e.caret), ("* x\n", 2));
    assert_eq!(expand("no caret", &ctx()).caret, 8);
}

#[test]
fn prompts_then_expand() {
    let ps = prompts_of("%^{Who|me|you|them} %\\1");
    assert_eq!(
        ps,
        vec![Prompt {
            label: "Who".into(),
            default: "me".into(),
            choices: vec!["me".into(), "you".into(), "them".into()],
            tags: false
        }]
    );
    let mut c = ctx();
    c.answers = vec!["you".into()];
    let e = expand("%^{Who|me|you|them} %\\1", &c);
    assert_eq!(e.text, "you you");
    assert_eq!(e.prompts, ps);
    // no answer: the default
    assert_eq!(expand("%^{Who|me|you}", &ctx()).text, "me");
    let p = prompts_of("%^{Title}");
    assert_eq!((p[0].default.as_str(), p[0].choices.len()), ("", 0));
}

#[test]
fn expand_tags_prompt() {
    let ps = prompts_of("* %^{T} %^g\n* %^G");
    assert_eq!(ps.len(), 3);
    assert!(!ps[0].tags && ps[1].tags && ps[2].tags);
    let mut c = ctx();
    c.answers = vec!["t".into(), "a:b".into(), ":c:".into()];
    assert_eq!(expand("* %^{T} %^g\n* %^G", &c).text, "* t :a:b:\n* :c:");
    c.answers = vec!["t".into(), "".into()];
    assert_eq!(expand("%^{T}%^g|%\\1", &c).text, "t|t");
}

#[test]
fn no_sexp_evaluated() {
    let t = "x %(shell-command \"touch x\") y %[~/f.org] z %^t w %^T";
    let e = expand(t, &ctx());
    assert_eq!(e.text, t);
    assert_eq!(
        e.unsupported,
        vec!["%(shell-command \"touch x\")", "%[~/f.org]", "%^t", "%^T"]
    );
    assert!(!std::path::Path::new("x").exists());
}

#[test]
fn expand_clipboard() {
    let mut c = ctx();
    c.clipboard = "clip".into();
    c.initial = "%U %?".into();
    let e = expand("%c|%x|%i", &c);
    assert_eq!(e.text, "clip|clip|%U %?");
    assert_eq!(e.caret, e.text.len());
}

#[test]
fn expand_is_lf_only() {
    let mut c = ctx();
    c.initial = "a\r\nb\rc".into();
    c.clipboard = "a\r\nb\rc".into();
    assert_eq!(expand("%i|%c", &c).text, "a\nb\nc|a\nb\nc");
    assert_eq!(expand("l1\r\nl2%?\r\n", &c).text, "l1\nl2\n");
}

#[test]
fn head_id_replaced() {
    let mut c = ctx();
    c.new_id = "1234-abcd".into();
    let h = expand_head(":PROPERTIES:\n:ID: ${id}\n:END:\n#+title: %<%Y-%m-%d>\n", &c);
    assert_eq!(h, ":PROPERTIES:\n:ID: 1234-abcd\n:END:\n#+title: 2026-11-21\n");
    assert_eq!(expand_head("%<%Y-%m-%d>.org", &c), "2026-11-21.org");
}

#[test]
fn expand_never_panics() {
    let odd = [
        "", "%", "%%%", "%^", "%^{", "%^{a|b", "%<", "%<%Y", "%(", "%(a", "%[", "%\\", "%\\0", "%\\9",
        "é%é", "%^{é|ü}ü%<é>", "日本%?語%", "%^", "100%", "%^{}", "%^{|}", "${id", "${id}",
    ];
    let mut c = ctx();
    c.initial = "é\r".into();
    for t in odd {
        let e = expand(t, &c);
        assert!(e.caret <= e.text.len() && e.text.is_char_boundary(e.caret), "{t:?}");
        let _ = prompts_of(t);
        let _ = expand_head(t, &c);
    }
    assert_eq!(expand("100%", &c).text, "100%");
    assert_eq!(expand("%^{a|b", &c).text, "%^{a|b");
}
