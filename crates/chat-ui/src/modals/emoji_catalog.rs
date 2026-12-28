// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EmojiCategory {
    #[default]
    Frequent,
    Smileys,
    Gestures,
    Celebration,
    Food,
    Objects,
    Symbols,
}

impl EmojiCategory {
    pub const ALL: [EmojiCategory; 7] = [
        EmojiCategory::Frequent,
        EmojiCategory::Smileys,
        EmojiCategory::Gestures,
        EmojiCategory::Celebration,
        EmojiCategory::Food,
        EmojiCategory::Objects,
        EmojiCategory::Symbols,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Frequent => "Frequently Used",
            Self::Smileys => "Smileys & Hearts",
            Self::Gestures => "Hands & People",
            Self::Celebration => "Celebration & Activity",
            Self::Food => "Food & Drink",
            Self::Objects => "Work, Tech & Travel",
            Self::Symbols => "Symbols & Signs",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Frequent => "Frequent",
            Self::Smileys => "Smileys",
            Self::Gestures => "Hands",
            Self::Celebration => "Party",
            Self::Food => "Food",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EmojiEntry {
    pub glyph: &'static str,
    pub shortcode: &'static str,
    pub name: &'static str,
    pub keywords: &'static str,
    pub category: EmojiCategory,
    pub supports_skin_tone: bool,
}

pub const SKIN_TONE_MODIFIERS: [Option<char>; 6] = [
    None,
    Some('\u{1F3FB}'), // Light
    Some('\u{1F3FC}'), // Medium-Light
    Some('\u{1F3FD}'), // Medium
    Some('\u{1F3FE}'), // Medium-Dark
    Some('\u{1F3FF}'), // Dark
];

pub const SKIN_TONE_LABELS: [&str; 6] = [
    "Default tone",
    "Light tone",
    "Medium-light tone",
    "Medium tone",
    "Medium-dark tone",
    "Dark tone",
];

pub const DEFAULT_FREQUENT: [&str; 18] = [
    "👍", "❤️", "😂", "🔥", "🙏", "🎉", "👀", "😊", "🙌", "💯", "😍", "🤔", "😭", "👏", "✨",
    "🚀", "👌", "🤝",
];

pub fn apply_skin_tone(entry: &EmojiEntry, tone: u8) -> String {
    if !entry.supports_skin_tone {
        return entry.glyph.to_owned();
    }
    let Some(modifier) = SKIN_TONE_MODIFIERS
        .get(tone as usize)
        .copied()
        .flatten()
    else {
        return entry.glyph.to_owned();
    };
    // Strip trailing variation selector FE0F before appending Fitzpatrick skin-tone modifier
    let base = entry.glyph.trim_end_matches('\u{FE0F}');
    let mut out = String::with_capacity(base.len() + 4);
    out.push_str(base);
    out.push(modifier);
    out
}

/// Strips Fitzpatrick skin-tone modifiers so frecency tracks base emojis cleanly across tones.
pub fn normalize_emoji_base(glyph: &str) -> String {
    glyph
        .chars()
        .filter(|&c| !('\u{1F3FB}'..='\u{1F3FF}').contains(&c))
        .collect()
}

pub fn find_entry_by_glyph(glyph: &str) -> Option<&'static EmojiEntry> {
    let base = normalize_emoji_base(glyph);
    let trimmed = base.trim_end_matches('\u{FE0F}');
    EMOJI_CATALOG.iter().find(|e| {
        e.glyph == glyph || e.glyph == base || e.glyph.trim_end_matches('\u{FE0F}') == trimmed
    })
}

/// Returns up to `limit` frequently used entries sorted by frecency score,
/// filled with smart everyday defaults until `limit` is reached.
pub fn frequent_entries(frecency: &HashMap<String, f64>, limit: usize) -> Vec<&'static EmojiEntry> {
    let mut scored: Vec<(f64, &'static EmojiEntry)> = frecency
        .iter()
        .filter(|&(_, &score)| score > 0.05)
        .filter_map(|(glyph, &score)| find_entry_by_glyph(glyph).map(|e| (score, e)))
        .collect();
    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.shortcode.cmp(b.1.shortcode))
    });

    let mut out: Vec<&'static EmojiEntry> = Vec::with_capacity(limit);
    for (_, entry) in scored {
        if out.len() >= limit {
            break;
        }
        if !out.iter().any(|e| e.glyph == entry.glyph) {
            out.push(entry);
        }
    }
    for default_glyph in DEFAULT_FREQUENT {
        if out.len() >= limit {
            break;
        }
        if let Some(entry) = find_entry_by_glyph(default_glyph)
            && !out.iter().any(|e| e.glyph == entry.glyph)
        {
            out.push(entry);
        }
    }
    out
}

/// Ranked multi-word + alias + emoticon + fuzzy search across the full emoji catalog,
/// boosted by the user's personal frecency scores.
pub fn search_emojis(
    query: &str,
    frecency: &HashMap<String, f64>,
    limit: usize,
) -> Vec<&'static EmojiEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return frequent_entries(frecency, limit);
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(f64, usize, &'static EmojiEntry)> = Vec::new();

    for (idx, entry) in EMOJI_CATALOG.iter().enumerate() {
        let mut total = 0.0f64;
        let mut all_matched = true;

        if entry.glyph == q {
            total += 2000.0;
        } else {
            let sc_low = entry.shortcode;
            let name_low = entry.name.to_ascii_lowercase();
            let kw = entry.keywords;

            for &tok in &tokens {
                let mut tok_score = 0.0f64;
                if sc_low == tok {
                    tok_score = 1000.0;
                } else if kw.split_whitespace().any(|w| w == tok) {
                    tok_score = 820.0;
                } else if sc_low.starts_with(tok) {
                    tok_score = 520.0;
                } else if kw.split_whitespace().any(|w| w.starts_with(tok))
                    || name_low.split_whitespace().any(|w| w.starts_with(tok))
                {
                    tok_score = 360.0;
                } else if sc_low.contains(tok) || name_low.contains(tok) || kw.contains(tok) {
                    tok_score = 180.0;
                } else if tok.len() >= 3 && is_subsequence(tok, sc_low) {
                    tok_score = 70.0;
                }

                if tok_score <= 0.0 {
                    all_matched = false;
                    break;
                }
                total += tok_score;
            }
        }

        if all_matched && total > 0.0 {
            let base_score = frecency
                .get(entry.glyph)
                .or_else(|| frecency.get(entry.glyph.trim_end_matches('\u{FE0F}')))
                .copied()
                .unwrap_or(0.0);
            // Frecency breaks ties and elevates personal favorites without overriding exact matches
            let boost = (base_score * 8.0).min(240.0);
            scored.push((total + boost, idx, entry));
        }
    }

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(limit).map(|(_, _, e)| e).collect()
}

pub fn entries_for_category(category: EmojiCategory) -> Vec<&'static EmojiEntry> {
    EMOJI_CATALOG
        .iter()
        .filter(|e| e.category == category)
        .collect()
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut n = needle.chars();
    let Some(mut cur) = n.next() else {
        return true;
    };
    for h in haystack.chars() {
        if h == cur {
            if let Some(next) = n.next() {
                cur = next;
            } else {
                return true;
            }
        }
    }
    false
}

macro_rules! e {
    ($g:expr, $sc:expr, $name:expr, $kw:expr, $cat:ident) => {
        EmojiEntry {
            glyph: $g,
            shortcode: $sc,
            name: $name,
            keywords: $kw,
            category: EmojiCategory::$cat,
            supports_skin_tone: false,
        }
    };
    ($g:expr, $sc:expr, $name:expr, $kw:expr, $cat:ident, tone) => {
        EmojiEntry {
            glyph: $g,
            shortcode: $sc,
            name: $name,
            keywords: $kw,
            category: EmojiCategory::$cat,
            supports_skin_tone: true,
        }
    };
}

pub const EMOJI_CATALOG: &[EmojiEntry] = &[
    // --- Smileys & Hearts ---
    e!("😀", "grinning", "Grinning Face", ":D happy smile feliz sonrisa", Smileys),
    e!("😃", "smiley", "Grinning Face With Big Eyes", ":D happy smile alegre", Smileys),
    e!("😄", "smile", "Grinning Face With Smiling Eyes", ":D happy laugh risa feliz", Smileys),
    e!("😁", "grin", "Beaming Face", "happy teeth sonrisa xd", Smileys),
    e!("😆", "laughing", "Grinning Squinting Face", "xd haha jaja laugh risa", Smileys),
    e!("😅", "sweat_smile", "Grinning Face With Sweat", "phew relief nervous nervioso uff jaja", Smileys),
    e!("🤣", "rofl", "Rolling on the Floor Laughing", "lmao lol haha jaja jajaja laugh risa", Smileys),
    e!("😂", "joy", "Face With Tears of Joy", "lol haha jaja jajaja laugh cry funny risa", Smileys),
    e!("🙂", "slightly_smiling", "Slightly Smiling Face", ":) ok fine bien sonrisa", Smileys),
    e!("🙃", "upside_down", "Upside-Down Face", "sarcasm silly ironic sarcastico", Smileys),
    e!("😉", "wink", "Winking Face", ";) flirt guiño", Smileys),
    e!("😊", "blush", "Smiling Face With Smiling Eyes", ":) happy warm cute feliz lindo gracias", Smileys),
    e!("😇", "innocent", "Smiling Face With Halo", "angel good santo", Smileys),
    e!("🥰", "smiling_hearts", "Smiling Face With Hearts", "love adore cute amor cariño tierno", Smileys),
    e!("😍", "heart_eyes", "Smiling Face With Heart-Eyes", "love crush enamorado amor", Smileys),
    e!("🤩", "star_struck", "Star-Struck", "wow amazing excited genial increible", Smileys),
    e!("😘", "kissing_heart", "Face Blowing a Kiss", "kiss love beso amor", Smileys),
    e!("😋", "yum", "Face Savoring Food", "delicious tasty rico comida", Smileys),
    e!("😛", "stuck_out_tongue", "Face With Tongue", ":P playful lengua broma", Smileys),
    e!("😜", "wink_tongue", "Winking Face With Tongue", ";P crazy loco broma", Smileys),
    e!("🤪", "zany", "Zany Face", "crazy goofy loco", Smileys),
    e!("🤑", "money_mouth", "Money-Mouth Face", "rich cash dinero plata", Smileys),
    e!("🤗", "hugging", "Smiling Face With Open Hands", "hug abrazo", Smileys),
    e!("🤭", "hand_over_mouth", "Face With Hand Over Mouth", "oops giggle ups", Smileys),
    e!("🤫", "shushing", "Shushing Face", "quiet secret shh silencio secreto", Smileys),
    e!("🤔", "thinking", "Thinking Face", "hmm wonder pensar duda", Smileys),
    e!("🫡", "saluting", "Saluting Face", "yes sir respect listo entendido saludo", Smileys),
    e!("🤐", "zipper_mouth", "Zipper-Mouth Face", "secret mute callado silencio", Smileys),
    e!("🤨", "raised_eyebrow", "Face With Raised Eyebrow", "skeptical sus dudoso", Smileys),
    e!("😐", "neutral", "Neutral Face", ":| meh ok serio", Smileys),
    e!("😑", "expressionless", "Expressionless Face", "-_- blank meh", Smileys),
    e!("😶", "no_mouth", "Face Without Mouth", "speechless silent mudo", Smileys),
    e!("😏", "smirk", "Smirking Face", "sly smug picaro", Smileys),
    e!("😒", "unamused", "Unamused Face", "meh annoyed aburrido", Smileys),
    e!("🙄", "rolling_eyes", "Face With Rolling Eyes", "eyeroll ugh whatever", Smileys),
    e!("😬", "grimacing", "Grimacing Face", "awkward yikes eek incomodo", Smileys),
    e!("😌", "relieved", "Relieved Face", "calm peace alivio tranquilo", Smileys),
    e!("😔", "pensive", "Pensive Face", "sad sorry triste pena", Smileys),
    e!("😪", "sleepy", "Sleepy Face", "tired sueño cansado", Smileys),
    e!("😴", "sleeping", "Sleeping Face", "zzz sleep tired dormir sueño", Smileys),
    e!("😷", "mask", "Face With Medical Mask", "sick covid enfermo", Smileys),
    e!("🤒", "thermometer_face", "Face With Thermometer", "sick fever fiebre enfermo", Smileys),
    e!("🤢", "nauseated", "Nauseated Face", "sick gross asco enfermo", Smileys),
    e!("🤮", "vomiting", "Face Vomiting", "sick puke asco", Smileys),
    e!("🤧", "sneezing", "Sneezing Face", "achoo cold resfrio", Smileys),
    e!("🥵", "hot_face", "Hot Face", "heat sweat calor", Smileys),
    e!("🥶", "cold_face", "Cold Face", "freezing frio helado", Smileys),
    e!("😵", "dizzy_face", "Face With Crossed-Out Eyes", "ko dead mareado", Smileys),
    e!("🤯", "mindblown", "Exploding Head", "wow shocked mind blown increible explotar", Smileys),
    e!("🤠", "cowboy", "Cowboy Hat Face", "yeehaw vaquero", Smileys),
    e!("🥳", "partying", "Partying Face", "party celebrate birthday fiesta cumple", Smileys),
    e!("😎", "sunglasses", "Smiling Face With Sunglasses", "cool awesome bakan genial", Smileys),
    e!("🤓", "nerd", "Nerd Face", "geek smart glasses estudioso", Smileys),
    e!("🧐", "monocle", "Face With Monocle", "inspect curious analizar revisar", Smileys),
    e!("😕", "confused", "Confused Face", ":/ unsure confundido", Smileys),
    e!("🫤", "diagonal_mouth", "Face With Diagonal Mouth", ":/ meh skeptical", Smileys),
    e!("😟", "worried", "Worried Face", "anxious concern preocupado", Smileys),
    e!("🙁", "frowning", "Slightly Frowning Face", ":( sad triste", Smileys),
    e!("😮", "open_mouth", "Face With Open Mouth", ":O wow surprised sorpresa", Smileys),
    e!("😯", "hushed", "Hushed Face", "wow quiet sorprendido", Smileys),
    e!("😲", "astonished", "Astonished Face", "shocked wow asombrado", Smileys),
    e!("😳", "flushed", "Flushed Face", "embarrassed shy verguenza", Smileys),
    e!("🥺", "pleading", "Pleading Face", "puppy please porfa porfavor", Smileys),
    e!("🥹", "holding_back_tears", "Face Holding Back Tears", "touched proud emotional emocionado", Smileys),
    e!("😨", "fearful", "Fearful Face", "scared miedo susto", Smileys),
    e!("😰", "cold_sweat", "Anxious Face With Sweat", "nervous stress estres nervioso", Smileys),
    e!("😢", "cry", "Crying Face", ":'( sad tear triste llorar", Smileys),
    e!("😭", "sob", "Loudly Crying Face", "cry sad tears llorar triste", Smileys),
    e!("😱", "scream", "Face Screaming in Fear", "shocked omg susto miedo", Smileys),
    e!("😖", "confounded", "Confounded Face", "frustrated frustrado", Smileys),
    e!("😣", "persevere", "Persevering Face", "struggle esfuerzo", Smileys),
    e!("😞", "disappointed", "Disappointed Face", ":( sad letdown decepcionado", Smileys),
    e!("😓", "sweat", "Downcast Face With Sweat", "tired hard work cansado", Smileys),
    e!("😩", "weary", "Weary Face", "tired exhausted cansado agotado", Smileys),
    e!("😤", "triumph", "Face With Steam From Nose", "hmph proud annoyed enojado", Smileys),
    e!("😡", "rage", "Enraged Face", "angry mad furious enojado furioso rabia", Smileys),
    e!("😠", "angry", "Angry Face", "mad enojado molesto", Smileys),
    e!("🤬", "cursing", "Face With Symbols on Mouth", "swear wtf angry puteando enojado", Smileys),
    e!("😈", "smiling_imp", "Smiling Face With Horns", "devil evil diablo", Smileys),
    e!("💀", "skull", "Skull", "dead lmao rip muerto", Smileys),
    e!("💩", "poop", "Pile of Poo", "crap shit caca", Smileys),
    e!("🤡", "clown", "Clown Face", "silly payaso", Smileys),
    e!("👻", "ghost", "Ghost", "boo spooky fantasma", Smileys),
    e!("🤖", "robot", "Robot", "ai bot tech", Smileys),
    e!("❤️", "heart", "Red Heart", "<3 love corazon amor rojo", Smileys),
    e!("🧡", "orange_heart", "Orange Heart", "love corazon naranja", Smileys),
    e!("💛", "yellow_heart", "Yellow Heart", "love corazon amarillo", Smileys),
    e!("💚", "green_heart", "Green Heart", "love corazon verde", Smileys),
    e!("💙", "blue_heart", "Blue Heart", "love corazon azul", Smileys),
    e!("💜", "purple_heart", "Purple Heart", "love corazon morado", Smileys),
    e!("🖤", "black_heart", "Black Heart", "love corazon negro", Smileys),
    e!("🤍", "white_heart", "White Heart", "love corazon blanco", Smileys),
    e!("💔", "broken_heart", "Broken Heart", "sad heartbreak corazon roto", Smileys),
    e!("❤️‍🔥", "heart_on_fire", "Heart on Fire", "passion love fuego corazon", Smileys),
    e!("💕", "two_hearts", "Two Hearts", "love amor corazones", Smileys),
    e!("💖", "sparkling_heart", "Sparkling Heart", "love brillo corazon", Smileys),
    e!("🫶", "heart_hands", "Heart Hands", "love thanks amor gracias", Smileys, tone),

    // --- Hands & People ---
    e!("👍", "thumbsup", "Thumbs Up", "+1 yes ok good like si bien dale", Gestures, tone),
    e!("👎", "thumbsdown", "Thumbs Down", "-1 no bad dislike mal", Gestures, tone),
    e!("👌", "ok_hand", "OK Hand", "ok perfect bueno dale perfecto", Gestures, tone),
    e!("🤌", "pinched_fingers", "Pinched Fingers", "italian chef kiss que", Gestures, tone),
    e!("✌️", "victory", "Victory Hand", "peace v paz", Gestures, tone),
    e!("🤞", "crossed_fingers", "Crossed Fingers", "luck hope suerte ojala", Gestures, tone),
    e!("🤟", "love_you", "Love-You Gesture", "rock love", Gestures, tone),
    e!("🤘", "metal", "Sign of the Horns", "rock metal", Gestures, tone),
    e!("🤙", "call_me", "Call Me Hand", "shaka phone llamar", Gestures, tone),
    e!("👈", "point_left", "Backhand Index Pointing Left", "left izquierda", Gestures, tone),
    e!("👉", "point_right", "Backhand Index Pointing Right", "right derecha", Gestures, tone),
    e!("👆", "point_up", "Backhand Index Pointing Up", "up arriba", Gestures, tone),
    e!("👇", "point_down", "Backhand Index Pointing Down", "down abajo", Gestures, tone),
    e!("☝️", "index_up", "Index Pointing Up", "one wait idea", Gestures, tone),
    e!("👋", "wave", "Waving Hand", "hello hi bye hola chao saludo", Gestures, tone),
    e!("🤚", "raised_back_of_hand", "Raised Back of Hand", "stop alto", Gestures, tone),
    e!("🖐️", "splayed_hand", "Hand With Fingers Splayed", "five highfive", Gestures, tone),
    e!("✋", "raised_hand", "Raised Hand", "stop highfive hola alto", Gestures, tone),
    e!("👏", "clap", "Clapping Hands", "applause bravo congrats aplauso", Gestures, tone),
    e!("🙌", "raised_hands", "Raising Hands", "yay hooray celebrate wena genial", Gestures, tone),
    e!("👐", "open_hands", "Open Hands", "hug jazz", Gestures, tone),
    e!("🙏", "pray", "Folded Hands", "please thanks namaste gracias porfa porfavor amen", Gestures, tone),
    e!("🤝", "handshake", "Handshake", "deal agree trato acuerdo", Gestures),
    e!("💪", "muscle", "Flexed Biceps", "strong gym workout fuerza vamos", Gestures, tone),
    e!("✊", "fist", "Raised Fist", "power solid fuerza", Gestures, tone),
    e!("👊", "punch", "Oncoming Fist", "bro fistbump puño", Gestures, tone),
    e!("✍️", "writing_hand", "Writing Hand", "write note escribir", Gestures, tone),
    e!("👀", "eyes", "Eyes", "look see watch mirar ojos atento", Gestures),
    e!("👁️", "eye", "Eye", "see ojo", Gestures),
    e!("🧠", "brain", "Brain", "smart think idea cerebro", Gestures),
    e!("🤷", "shrug", "Person Shrugging", "idk dunno nose", Gestures, tone),
    e!("🤦", "facepalm", "Person Facepalming", "doh ugh fail", Gestures, tone),
    e!("🙆", "ok_person", "Person Gesturing OK", "yes ok", Gestures, tone),
    e!("🙅", "no_person", "Person Gesturing No", "no stop", Gestures, tone),
    e!("🙋", "raising_hand", "Person Raising Hand", "me question yo", Gestures, tone),
    e!("🏃", "runner", "Person Running", "run fast hurry correr", Gestures, tone),
    e!("💃", "dancer", "Woman Dancing", "dance party bailar", Gestures, tone),
    e!("🕺", "man_dancing", "Man Dancing", "dance party bailar", Gestures, tone),
    e!("🫂", "people_hugging", "People Hugging", "hug comfort abrazo", Gestures),

    // --- Celebration & Activity ---
    e!("🎉", "tada", "Party Popper", "party celebrate congrats fiesta felicidades", Celebration),
    e!("🎊", "confetti", "Confetti Ball", "party celebrate fiesta", Celebration),
    e!("🎈", "balloon", "Balloon", "birthday party globo cumple", Celebration),
    e!("🎁", "gift", "Wrapped Gift", "present birthday regalo", Celebration),
    e!("🎂", "birthday", "Birthday Cake", "cake cumple torta", Celebration),
    e!("🔥", "fire", "Fire", "hot lit awesome fuego bakan", Celebration),
    e!("✨", "sparkles", "Sparkles", "magic clean shine brillo magia", Celebration),
    e!("⭐", "star", "Star", "favorite great estrella", Celebration),
    e!("🌟", "glowing_star", "Glowing Star", "shine bright estrella", Celebration),
    e!("💥", "boom", "Collision", "explode bang explosion", Celebration),
    e!("⚡", "zap", "High Voltage", "fast lightning energy rayo rapido", Celebration),
    e!("🏆", "trophy", "Trophy", "win winner champion trofeo ganador", Celebration),
    e!("🥇", "first_place", "1st Place Medal", "gold win primero oro", Celebration),
    e!("🎯", "dart", "Bullseye", "target goal focus meta objetivo", Celebration),
    e!("🚀", "rocket", "Rocket", "launch ship fast cohete vamos", Celebration),
    e!("🎵", "musical_note", "Musical Note", "music song musica", Celebration),
    e!("🎶", "notes", "Musical Notes", "music song musica", Celebration),
    e!("🎤", "microphone", "Microphone", "voice sing podcast microfono", Celebration),
    e!("🎧", "headphones", "Headphone", "music audio audifonos", Celebration),
    e!("🎬", "clapper", "Clapper Board", "movie video film pelicula", Celebration),
    e!("🎮", "video_game", "Video Game", "gaming play juego", Celebration),
    e!("⚽", "soccer", "Soccer Ball", "football futbol", Celebration),
    e!("🏀", "basketball", "Basketball", "sport basquet", Celebration),
    e!("🎾", "tennis", "Tennis", "sport tenis", Celebration),
    e!("🏋️", "weight_lifter", "Person Lifting Weights", "gym workout entrenar", Celebration),
    e!("🚴", "bicyclist", "Person Biking", "bike cycle bici", Celebration),
    e!("☀️", "sunny", "Sun", "sun weather sol", Celebration),
    e!("🌙", "crescent_moon", "Crescent Moon", "night moon luna noche", Celebration),
    e!("🌧️", "rain", "Cloud With Rain", "weather lluvia", Celebration),
    e!("🌈", "rainbow", "Rainbow", "color arcoiris", Celebration),
    e!("🐶", "dog", "Dog Face", "puppy pet perro", Celebration),
    e!("🐱", "cat", "Cat Face", "kitty pet gato", Celebration),
    e!("🐐", "goat", "Goat", "greatest cabra", Celebration),
    e!("🦅", "eagle", "Eagle", "bird aguila", Celebration),
    e!("🐝", "bee", "Honeybee", "bug abeja", Celebration),
    e!("🌸", "cherry_blossom", "Cherry Blossom", "flower flor", Celebration),
    e!("🌹", "rose", "Rose", "flower love rosa", Celebration),
    e!("🌿", "herb", "Herb", "plant green hoja", Celebration),
    e!("🍀", "four_leaf_clover", "Four Leaf Clover", "luck suerte trebol", Celebration),

    // --- Food & Drink ---
    e!("☕", "coffee", "Hot Beverage", "cafe espresso morning", Food),
    e!("🍵", "tea", "Teacup Without Handle", "te matcha green", Food),
    e!("🧉", "mate", "Mate", "drink tea yerba", Food),
    e!("🍺", "beer", "Beer Mug", "drink cerveza chela", Food),
    e!("🍻", "beers", "Clinking Beer Mugs", "cheers salud cerveza chelas", Food),
    e!("🥂", "champagne_glasses", "Clinking Glasses", "cheers toast salud brindis", Food),
    e!("🍷", "wine", "Wine Glass", "drink vino copa", Food),
    e!("🥃", "whisky", "Tumbler Glass", "drink trago whisky", Food),
    e!("🍸", "cocktail", "Cocktail Glass", "drink trago", Food),
    e!("💧", "droplet", "Droplet", "water agua", Food),
    e!("🍕", "pizza", "Pizza", "food comida", Food),
    e!("🍔", "hamburger", "Hamburger", "burger food hamburguesa", Food),
    e!("🍟", "fries", "French Fries", "food papas fritas", Food),
    e!("🌭", "hotdog", "Hot Dog", "completo food", Food),
    e!("🌮", "taco", "Taco", "food mexican", Food),
    e!("🌯", "burrito", "Burrito", "wrap food", Food),
    e!("🍣", "sushi", "Sushi", "food japanese", Food),
    e!("🍜", "ramen", "Steaming Bowl", "noodles soup sopa", Food),
    e!("🥩", "steak", "Cut of Meat", "asado carne meat bbq", Food),
    e!("🥗", "salad", "Green Salad", "healthy ensalada", Food),
    e!("🥪", "sandwich", "Sandwich", "lunch food", Food),
    e!("🥐", "croissant", "Croissant", "breakfast bread desayuno", Food),
    e!("🍞", "bread", "Bread", "pan", Food),
    e!("🧀", "cheese", "Cheese Wedge", "queso", Food),
    e!("🍳", "cooking", "Cooking", "egg breakfast huevo", Food),
    e!("🥑", "avocado", "Avocado", "palta", Food),
    e!("🍎", "apple", "Red Apple", "fruit manzana", Food),
    e!("🍌", "banana", "Banana", "fruit platano", Food),
    e!("🍓", "strawberry", "Strawberry", "fruit frutilla fresa", Food),
    e!("🍰", "cake", "Shortcake", "dessert torta pastel", Food),
    e!("🍫", "chocolate", "Chocolate Bar", "sweet dulce", Food),
    e!("🍦", "icecream", "Soft Ice Cream", "helado dessert", Food),
    e!("🍪", "cookie", "Cookie", "galleta sweet", Food),
    e!("🍿", "popcorn", "Popcorn", "movie cabritas palomitas", Food),

    // --- Work, Tech & Travel ---
    e!("💻", "laptop", "Laptop", "code dev computer work compu trabajo", Objects),
    e!("🖥️", "desktop", "Desktop Computer", "pc monitor pantalla", Objects),
    e!("⌨️", "keyboard", "Keyboard", "type teclado", Objects),
    e!("📱", "phone", "Mobile Phone", "cell celular telefono", Objects),
    e!("📞", "telephone", "Telephone Receiver", "call llamar telefono", Objects),
    e!("📧", "email", "E-Mail", "mail correo", Objects),
    e!("📬", "mailbox", "Open Mailbox", "mail inbox correo", Objects),
    e!("💬", "speech_balloon", "Speech Balloon", "chat message mensaje", Objects),
    e!("📢", "loudspeaker", "Loudspeaker", "announce anuncio", Objects),
    e!("🔔", "bell", "Bell", "notify alert campana notificacion", Objects),
    e!("🔕", "no_bell", "Bell With Slash", "mute silent silenciar", Objects),
    e!("🐛", "bug", "Bug", "issue error bicho", Objects),
    e!("🔧", "wrench", "Wrench", "fix tool reparar herramienta", Objects),
    e!("🔨", "hammer", "Hammer", "build tool martillo", Objects),
    e!("⚙️", "gear", "Gear", "settings config ajustes", Objects),
    e!("🧪", "test_tube", "Test Tube", "experiment lab test prueba", Objects),
    e!("🔬", "microscope", "Microscope", "inspect science investigar", Objects),
    e!("💡", "bulb", "Light Bulb", "idea bright luz", Objects),
    e!("🔋", "battery", "Battery", "power bateria", Objects),
    e!("🔌", "plug", "Electric Plug", "power enchufe", Objects),
    e!("🔒", "lock", "Locked", "secure e2ee private seguro candado", Objects),
    e!("🔓", "unlock", "Unlocked", "open abierto", Objects),
    e!("🔑", "key", "Key", "access password llave clave", Objects),
    e!("🛡️", "shield", "Shield", "security protect escudo seguridad", Objects),
    e!("📌", "pushpin", "Pushpin", "pin fijar", Objects),
    e!("📍", "round_pushpin", "Round Pushpin", "location map ubicacion mapa", Objects),
    e!("📎", "paperclip", "Paperclip", "attach file adjuntar", Objects),
    e!("📝", "memo", "Memo", "note write nota escribir", Objects),
    e!("📄", "page", "Page Facing Up", "doc file documento archivo", Objects),
    e!("📁", "folder", "File Folder", "dir carpeta", Objects),
    e!("📚", "books", "Books", "read study libros leer", Objects),
    e!("🔍", "mag", "Magnifying Glass", "search find buscar lupa", Objects),
    e!("📸", "camera", "Camera With Flash", "photo foto camara", Objects),
    e!("🎥", "movie_camera", "Movie Camera", "video grabar", Objects),
    e!("📅", "calendar", "Calendar", "date schedule fecha calendario", Objects),
    e!("⏰", "alarm_clock", "Alarm Clock", "time reminder hora alarma", Objects),
    e!("⏳", "hourglass", "Hourglass Not Done", "wait time esperar tiempo", Objects),
    e!("⏱️", "stopwatch", "Stopwatch", "fast timer tiempo", Objects),
    e!("💰", "moneybag", "Money Bag", "money cash dinero plata", Objects),
    e!("💵", "dollar", "Dollar Banknote", "money cash dolar plata", Objects),
    e!("💳", "credit_card", "Credit Card", "pay tarjeta pago", Objects),
    e!("🧾", "receipt", "Receipt", "bill boleta factura", Objects),
    e!("📈", "chart_up", "Chart Increasing", "growth stonks subir grafico", Objects),
    e!("📉", "chart_down", "Chart Decreasing", "drop bajar grafico", Objects),
    e!("📦", "package", "Package", "box ship delivery caja envio", Objects),
    e!("🏠", "house", "House", "home casa hogar", Objects),
    e!("🏢", "office", "Office Building", "work oficina", Objects),
    e!("✈️", "airplane", "Airplane", "flight travel avion viaje", Objects),
    e!("🚁", "helicopter", "Helicopter", "drone fly helicoptero dron", Objects),
    e!("🚗", "car", "Automobile", "drive auto coche", Objects),
    e!("🚕", "taxi", "Taxi", "uber cab", Objects),
    e!("🚆", "train", "Train", "metro tren", Objects),
    e!("🚢", "ship", "Ship", "boat barco", Objects),
    e!("🌍", "earth", "Globe", "world mundo tierra", Objects),
    e!("🇺🇸", "flag_us", "United States", "usa us bandera", Objects),
    e!("🇬🇧", "flag_gb", "United Kingdom", "uk gb bandera", Objects),
    e!("🇪🇺", "flag_eu", "European Union", "eu europe bandera", Objects),
    e!("🇪🇸", "flag_es", "Spain", "spain espana es bandera", Objects),
    e!("🇨🇱", "flag_cl", "Chile", "chile cl bandera", Objects),
    e!("🇦🇷", "flag_ar", "Argentina", "argentina ar bandera", Objects),
    e!("🇧🇷", "flag_br", "Brazil", "brazil brasil br bandera", Objects),
    e!("🇲🇽", "flag_mx", "Mexico", "mexico mx bandera", Objects),
    e!("🇮🇱", "flag_il", "Israel", "israel il bandera", Objects),
    e!("🇯🇵", "flag_jp", "Japan", "japan japon jp bandera", Objects),

    // --- Symbols & Signs ---
    e!("✅", "check", "Check Mark Button", "yes done ok listo si aprobado", Symbols),
    e!("✔️", "heavy_check", "Check Mark", "yes done ok listo", Symbols),
    e!("❌", "x", "Cross Mark", "no cancel wrong error mal", Symbols),
    e!("🚫", "no_entry", "Prohibited", "block ban prohibido no", Symbols),
    e!("⚠️", "warning", "Warning", "alert caution cuidado alerta", Symbols),
    e!("🚨", "rotating_light", "Police Car Light", "emergency urgent urgente alerta", Symbols),
    e!("❗", "exclamation", "Red Exclamation Mark", "important bang importante", Symbols),
    e!("❓", "question", "Red Question Mark", "what pregunta duda", Symbols),
    e!("💯", "100", "Hundred Points", "perfect exact cien perfecto", Symbols),
    e!("➕", "plus", "Plus", "add mas", Symbols),
    e!("➖", "minus", "Minus", "remove menos", Symbols),
    e!("➡️", "arrow_right", "Right Arrow", "next derecha", Symbols),
    e!("⬅️", "arrow_left", "Left Arrow", "back izquierda", Symbols),
    e!("⬆️", "arrow_up", "Up Arrow", "arriba", Symbols),
    e!("⬇️", "arrow_down", "Down Arrow", "abajo", Symbols),
    e!("🔄", "arrows_counterclockwise", "Counterclockwise Arrows", "sync refresh reload recargar", Symbols),
    e!("♻️", "recycle", "Recycling Symbol", "green reciclar", Symbols),
    e!("🆕", "new", "NEW Button", "nuevo", Symbols),
    e!("🆓", "free", "FREE Button", "gratis", Symbols),
    e!("🔝", "top", "TOP Arrow", "best arriba", Symbols),
    e!("🔴", "red_circle", "Red Circle", "dot rojo", Symbols),
    e!("🟠", "orange_circle", "Orange Circle", "dot naranja", Symbols),
    e!("🟡", "yellow_circle", "Yellow Circle", "dot amarillo", Symbols),
    e!("🟢", "green_circle", "Green Circle", "online dot verde", Symbols),
    e!("🔵", "blue_circle", "Blue Circle", "dot azul", Symbols),
    e!("🟣", "purple_circle", "Purple Circle", "dot morado", Symbols),
    e!("⚫", "black_circle", "Black Circle", "dot negro", Symbols),
    e!("⚪", "white_circle", "White Circle", "dot blanco", Symbols),
    e!("💤", "zzz", "Zzz", "sleep tired dormir", Symbols),
    e!("💭", "thought_balloon", "Thought Balloon", "think idea pensar", Symbols),
];
