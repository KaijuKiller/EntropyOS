//! Settings › Users: the people who can log in. Changing anyone but your own
//! password goes through `entropy-system` (admin password).

use super::{Act, Confirm, Form, FormField, Key, Submit, system_setting};
use crate::pages::{Field, Row};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    pub name: String,
    pub full: String,
    pub admin: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub users: Vec<User>,
    pub me: String,
    pub auto_login: String,
    pub user_menu: bool,
}

pub fn probe() -> State {
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let group = std::fs::read_to_string("/etc/group").unwrap_or_default();
    State {
        users: parse(&passwd, &group),
        me: std::env::var("USER").unwrap_or_default(),
        auto_login: system_setting("autoLogin").unwrap_or_default(),
        user_menu: system_setting("userMenu").is_some_and(|v| v == "true"),
    }
}

/// People (uid 1000 and up, with a login shell) from /etc/passwd, and who
/// is in `wheel`.
pub fn parse(passwd: &str, group: &str) -> Vec<User> {
    let wheel: Vec<&str> = group
        .lines()
        .find(|l| l.starts_with("wheel:"))
        .and_then(|l| l.split(':').nth(3))
        .map(|m| m.split(',').filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let uid: u32 = f.get(2)?.parse().ok()?;
            let shell = f.get(6).copied().unwrap_or("");
            if !(1000..60000).contains(&uid)
                || shell.ends_with("nologin")
                || shell.ends_with("/false")
            {
                return None;
            }
            let full = f
                .get(4)
                .and_then(|g| g.split(',').next())
                .unwrap_or("")
                .to_string();
            Some(User {
                name: f[0].into(),
                full,
                admin: wheel.contains(&f[0]),
            })
        })
        .collect()
}

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![
        Row::Blank,
        Row::Head("USERS".into(), "Enter for options · a adds".into()),
        Row::Blank,
    ];
    let Some(st) = st else {
        rows.push(Row::Note("Reading the users…".into()));
        return rows;
    };
    for u in &st.users {
        rows.push(Row::Item {
            glyph: if u.name == st.me {
                "●".into()
            } else {
                String::new()
            },
            name: u.name.clone(),
            kind: if u.admin {
                "admin".into()
            } else {
                "standard".into()
            },
            note: [
                u.full.clone(),
                if u.name == st.me {
                    "you".into()
                } else {
                    String::new()
                },
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
            field: Field::Sys(format!("user:{}", u.name)),
        });
    }
    rows.push(Row::Item {
        glyph: String::new(),
        name: "Add a user…".into(),
        kind: String::new(),
        note: String::new(),
        field: Field::Sys("add".into()),
    });
    if let Some(me) = st.users.iter().find(|u| u.name == st.me) {
        rows.push(Row::Blank);
        rows.push(Row::Head(me.name.to_uppercase(), "you".into()));
        rows.push(Row::Blank);
        rows.push(Row::Choice {
            label: "Full name".into(),
            value: if me.full.is_empty() {
                "—".into()
            } else {
                me.full.clone()
            },
            field: Field::Sys("fullname".into()),
        });
        rows.push(Row::Item {
            glyph: String::new(),
            name: "Change password…".into(),
            kind: String::new(),
            note: "asks for the old one".into(),
            field: Field::Sys("passwd".into()),
        });
        rows.push(Row::Check {
            label: "Log in automatically".into(),
            on: st.auto_login == st.me,
            field: Field::Sys("autologin".into()),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Head("LOGIN SCREEN".into(), String::new()));
    rows.push(Row::Blank);
    rows.push(Row::Check {
        label: "Show the user list".into(),
        on: st.user_menu,
        field: Field::Sys("usermenu".into()),
    });
    rows.push(Row::Note(
        "Anything but your own password needs the admin password; login".into(),
    ));
    rows.push(Row::Note("screen changes also rebuild the system.".into()));
    rows
}

pub fn add(name: &str, full: &str, password: &str, kind: &str) -> Act {
    let name = name.trim();
    if name.is_empty() || password.is_empty() {
        return Act::Msg("A user name and a password are needed.".into());
    }
    let kind = if kind == "Administrator" {
        "admin"
    } else {
        "standard"
    };
    Act::admin(
        &format!("Adding {name}"),
        &["useradd", name, full.trim(), kind],
        Some(format!("{password}\n")),
    )
}

pub fn full_name(user: &str, full: &str) -> Act {
    Act::admin("Changing your name", &["fullname", user, full.trim()], None)
}

pub fn key(st: &Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    let (kind, arg) = field.split_once(':').unwrap_or((field, ""));
    let json = |s: &str| format!("\"{s}\"");
    match (kind, k) {
        ("add", Key::Enter) | (_, Key::Char('a')) => Act::Form(Form {
            title: " Add a user ".into(),
            fields: vec![
                FormField::text("User name", ""),
                FormField::text("Full name", ""),
                FormField::secret("Password"),
                FormField::choice("Type", &["Standard", "Administrator"]),
            ],
            sel: 0,
            submit: Submit::AddUser,
            note: "lower case, no spaces · Tab next · Enter add".into(),
        }),
        ("user", Key::Enter | Key::Del) => {
            let Some(u) = st.users.iter().find(|u| u.name == arg) else {
                return Act::None;
            };
            if u.name == st.me {
                return Act::Msg("That's you: change your name and password below.".into());
            }
            let (label, to) = if u.admin {
                ("Make standard", "standard")
            } else {
                ("Make administrator", "admin")
            };
            Act::Confirm(Confirm::new(
                &format!(" {} ", u.name),
                &[&format!(
                    "  {} · {}",
                    if u.full.is_empty() { &u.name } else { &u.full },
                    if u.admin { "administrator" } else { "standard" }
                )],
                vec![
                    (
                        label,
                        Act::admin(
                            &format!("Changing {}", u.name),
                            &["usertype", &u.name, to],
                            None,
                        ),
                    ),
                    (
                        "Remove, with their files",
                        Act::admin(&format!("Removing {}", u.name), &["userdel", &u.name], None),
                    ),
                    ("Cancel", Act::None),
                ],
            ))
        }
        ("fullname", Key::Enter | Key::Left | Key::Right) => {
            let cur = st
                .users
                .iter()
                .find(|u| u.name == st.me)
                .map(|u| u.full.clone())
                .unwrap_or_default();
            Act::Form(Form {
                title: " Full name ".into(),
                fields: vec![FormField::text("Name", &cur)],
                sel: 0,
                submit: Submit::FullName(st.me.clone()),
                note: "shown on the login screen · Enter save".into(),
            })
        }
        ("passwd", Key::Enter) => Act::Terminal(vec!["passwd".into()]),
        ("autologin", Key::Enter) => {
            let on = st.auto_login == st.me;
            let value = if on { json("") } else { json(&st.me) };
            Act::Confirm(Confirm::new(
                if on {
                    " Stop logging in automatically? "
                } else {
                    " Log in automatically? "
                },
                &[
                    if on {
                        "  The login screen will ask for your password again."
                    } else {
                        "  Anyone who turns on this computer gets your desktop."
                    },
                    "  Needs the admin password and a system rebuild.",
                ],
                vec![
                    (
                        "Change",
                        Act::admin("Changing the login", &["set", "autoLogin", &value], None),
                    ),
                    ("Cancel", Act::None),
                ],
            ))
        }
        ("usermenu", Key::Enter) => Act::admin(
            "Changing the login screen",
            &[
                "set",
                "userMenu",
                if st.user_menu { "false" } else { "true" },
            ],
            None,
        ),
        _ => Act::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_users() {
        let passwd = "root:x:0:0:System administrator:/root:/bin/sh\nalex:x:1000:100:Alex Rivera,,,:/home/alex:/run/current-system/sw/bin/bash\nsam:x:1001:100::/home/sam:/bin/bash\nnixbld1:x:30001:30000::/var/empty:/run/current-system/sw/bin/nologin\n";
        let group = "wheel:x:1:alex\nusers:x:100:\n";
        let u = parse(passwd, group);
        assert_eq!(u.len(), 2);
        assert_eq!(
            u[0],
            User {
                name: "alex".into(),
                full: "Alex Rivera".into(),
                admin: true
            }
        );
        assert!(!u[1].admin);
    }
}
