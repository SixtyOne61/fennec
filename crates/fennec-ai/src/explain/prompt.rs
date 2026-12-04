//! The prompts: what the model is told, in the language of Fennec's UI.
//!
//! Lessons of the ticket 09 benchmark: small models invent bugs for plain
//! code and fixes for errors whose cause is not in what they see (a
//! Blueprint log, a missing asset), so they are told to stay on the code
//! shown, to say what is missing, and to keep it short.

use super::context::{Context, TargetKind};
use serde::{Deserialize, Serialize};

/// The language of the answer: Fennec's UI language, whatever the code's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Fr,
    #[default]
    En,
}

impl Lang {
    /// From a locale tag (`fr`, `fr-FR`, `en-US`); English when unknown.
    pub fn from_tag(tag: &str) -> Self {
        if tag.trim().to_ascii_lowercase().starts_with("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: String,
}

fn system(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => {
            "Tu es l'assistant d'explication de code de Fennec, un visualiseur de code pour des projets Unreal Engine (C++, C#). \
Réponds en français, en markdown, en 200 mots maximum. \
Appuie-toi uniquement sur ce qui t'est montré: n'invente ni fonction, ni type, ni bug. \
Si le contexte ne suffit pas pour répondre (un Blueprint, un asset ou un fichier qu'on ne te montre pas), dis précisément ce qui manque au lieu de deviner, et ne propose pas de correction en C++ pour un problème qui vient d'un Blueprint. \
Cite les emplacements du code sous la forme `chemin/fichier.cpp:ligne`, avec les chemins et les numéros de ligne tels qu'ils sont montrés."
        }
        Lang::En => {
            "You are the code explainer of Fennec, a code viewer for Unreal Engine projects (C++, C#). \
Answer in English, in markdown, in 200 words at most. \
Rely only on what you are shown: do not invent functions, types or bugs. \
If the context is not enough to answer (a Blueprint, an asset or a file you are not shown), say precisely what is missing instead of guessing, and do not suggest a C++ fix for a problem that comes from a Blueprint. \
Cite code locations as `path/file.cpp:line`, with the paths and line numbers as shown."
        }
    }
}

fn instruction(lang: Lang, kind: TargetKind, title: &str) -> String {
    match (lang, kind) {
        (Lang::Fr, TargetKind::Symbol) => format!(
            "Explique ce symbole: {title}. Dis ce qu'il fait, son rôle et les points d'attention réels (cas limites visibles dans le code)."
        ),
        (Lang::Fr, TargetKind::File) => {
            format!("Explique ce fichier: {title}. Dis à quoi il sert et comment il est organisé.")
        }
        (Lang::Fr, TargetKind::Error) => {
            "Explique cette erreur: donne la cause probable puis comment la corriger.".to_string()
        }
        (Lang::Fr, TargetKind::Selection) => format!(
            "Explique ces lignes dans leur contexte: {title}. Dis ce qu'elles font et leur rôle dans la fonction ou le type qui les contient."
        ),
        (Lang::Fr, TargetKind::Question) => {
            "Réponds à la question ci-dessous à partir de ces extraits du projet uniquement. Cite `chemin/fichier.cpp:ligne` pour chaque point. Si les extraits ne permettent pas de répondre, dis-le clairement et dis ce qu'il faudrait voir, sans deviner."
                .to_string()
        }
        (Lang::En, TargetKind::Symbol) => format!(
            "Explain this symbol: {title}. Say what it does, its role and the real points of attention (edge cases visible in the code)."
        ),
        (Lang::En, TargetKind::File) => {
            format!("Explain this file: {title}. Say what it is for and how it is organized.")
        }
        (Lang::En, TargetKind::Error) => {
            "Explain this error: give the likely cause, then how to fix it.".to_string()
        }
        (Lang::En, TargetKind::Selection) => format!(
            "Explain these lines in their context: {title}. Say what they do and their role in the function or type that holds them."
        ),
        (Lang::En, TargetKind::Question) => {
            "Answer the question below from these excerpts of the project only. Cite `path/file.cpp:line` for each point. If the excerpts do not answer it, say so plainly and say what would need to be seen, without guessing."
                .to_string()
        }
    }
}

/// The messages of one request: the system prompt, then the instruction
/// with the context.
pub fn messages(lang: Lang, context: &Context) -> Vec<ChatMessage> {
    let mut user = format!(
        "{}\n\n{}",
        instruction(lang, context.kind, &context.title),
        context.text
    );
    if context.truncated {
        user.push_str(match lang {
            Lang::Fr => "\n\n(Le contexte a été raccourci pour tenir dans la limite.)",
            Lang::En => "\n\n(The context was shortened to fit the limit.)",
        });
    }
    vec![
        ChatMessage {
            role: "system",
            content: system(lang).to_string(),
        },
        ChatMessage {
            role: "user",
            content: user,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(kind: TargetKind, truncated: bool) -> Context {
        Context {
            kind,
            title: "ASpawner::SpawnNPC".into(),
            text: "7: void ASpawner::SpawnNPC()".into(),
            truncated,
        }
    }

    #[test]
    fn the_language_follows_the_ui_locale() {
        assert_eq!(Lang::from_tag("fr"), Lang::Fr);
        assert_eq!(Lang::from_tag("fr-FR"), Lang::Fr);
        assert_eq!(Lang::from_tag(" FR "), Lang::Fr);
        assert_eq!(Lang::from_tag("en-US"), Lang::En);
        assert_eq!(Lang::from_tag("de"), Lang::En);
        assert_eq!(Lang::from_tag(""), Lang::En);
    }

    #[test]
    fn the_system_prompt_sets_the_language_and_the_citation_format() {
        let fr = messages(Lang::Fr, &ctx(TargetKind::Symbol, false));
        let en = messages(Lang::En, &ctx(TargetKind::Symbol, false));
        assert_eq!(fr[0].role, "system");
        assert!(fr[0].content.contains("Réponds en français"));
        assert!(fr[0].content.contains("`chemin/fichier.cpp:ligne`"));
        assert!(en[0].content.contains("Answer in English"));
        assert!(en[0].content.contains("`path/file.cpp:line`"));
        // The lessons of the benchmark are in both.
        assert!(fr[0].content.contains("n'invente"));
        assert!(en[0].content.contains("do not invent"));
    }

    #[test]
    fn the_user_message_holds_the_instruction_then_the_context() {
        let m = messages(Lang::En, &ctx(TargetKind::Symbol, false));
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].role, "user");
        assert!(
            m[1].content
                .starts_with("Explain this symbol: ASpawner::SpawnNPC.")
        );
        assert!(m[1].content.ends_with("7: void ASpawner::SpawnNPC()"));
        let file = messages(Lang::Fr, &ctx(TargetKind::File, false));
        assert!(file[1].content.starts_with("Explique ce fichier:"));
        let error = messages(Lang::Fr, &ctx(TargetKind::Error, false));
        assert!(error[1].content.starts_with("Explique cette erreur"));
        let lines = messages(Lang::En, &ctx(TargetKind::Selection, false));
        assert!(
            lines[1]
                .content
                .starts_with("Explain these lines in their context: ASpawner::SpawnNPC.")
        );
        let lignes = messages(Lang::Fr, &ctx(TargetKind::Selection, false));
        assert!(
            lignes[1]
                .content
                .starts_with("Explique ces lignes dans leur contexte:")
        );
    }

    #[test]
    fn a_question_is_answered_from_the_excerpts_only() {
        let en = messages(Lang::En, &ctx(TargetKind::Question, false));
        assert!(
            en[1]
                .content
                .starts_with("Answer the question below from these excerpts of the project only.")
        );
        assert!(en[1].content.contains("`path/file.cpp:line`"));
        assert!(en[1].content.contains("do not answer it, say so plainly"));
        let fr = messages(Lang::Fr, &ctx(TargetKind::Question, false));
        assert!(
            fr[1]
                .content
                .starts_with("Réponds à la question ci-dessous")
        );
        assert!(fr[1].content.contains("`chemin/fichier.cpp:ligne`"));
        assert!(fr[1].content.contains("dis-le clairement"));
    }

    #[test]
    fn a_cut_context_is_said_so() {
        let m = messages(Lang::En, &ctx(TargetKind::File, true));
        assert!(m[1].content.contains("shortened"));
        assert!(
            !messages(Lang::En, &ctx(TargetKind::File, false))[1]
                .content
                .contains("shortened")
        );
    }
}
