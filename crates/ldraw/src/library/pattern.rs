use std::iter::Peekable;
use std::str::Chars;

/// What a search looks for: words that must all appear, in any order and in upper or lower case. Each word may be a
/// regular expression with `. [] () | * + ? ^ $` and `\d \w \s`.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    words: Vec<Word>,
}

#[derive(Clone, Debug)]
enum Word {
    Plain(String),
    Expression(Choice),
}

/// Sequences of which one must fit.
type Choice = Vec<Vec<Piece>>;

/// Something that appears several times.
#[derive(Clone, Debug)]
struct Piece {
    item: Item,
    least: usize,
    most: usize,
}

#[derive(Clone, Debug)]
enum Item {
    Any,
    OneOf {
        ranges: Vec<(char, char)>,
        not: bool,
    },
    Group(Choice),
    Start,
    End,
    /// Where a word starts or ends.
    Edge,
}

/// After so many comparisons an expression counts as not fitting, as some would take for ever.
const MOST_STEPS: usize = 20_000;
/// How deep groups may be nested.
const DEEPEST: usize = 20;

impl Pattern {
    /// Reads what somebody typed. Nothing if it is no valid expression.
    pub fn new(text: &str) -> Option<Self> {
        let expression = |text: &str| {
            let mut rest = text.chars().peekable();
            let choice = choice(&mut rest, 0)?;
            rest.next().is_none().then_some(Word::Expression(choice))
        };
        let is_plain = |word: &str| !word.contains(['.', '[', '(', '|', '*', '+', '?', '^', '$', '\\', ')', ']', '{']);
        let word = |word: &str| {
            if is_plain(word) { Some(Word::Plain(word.to_lowercase())) } else { expression(word) }
        };
        let words = text.split_whitespace().map(word).collect::<Option<Vec<_>>>();
        // A space may also belong to an expression.
        Some(Self { words: words.or_else(|| Some(vec![expression(text)?]))? })
    }

    /// Takes every sign for itself.
    pub fn plain(text: &str) -> Self {
        Self { words: text.split_whitespace().map(|word| Word::Plain(word.to_lowercase())).collect() }
    }

    /// Whether everything fits, so that there is nothing to look for.
    pub const fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether a text has all the words.
    pub fn finds(&self, text: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        let text = text.to_lowercase();
        self.words.iter().all(|word| match word {
            Word::Plain(word) => text.contains(&**word),
            Word::Expression(choice) => {
                let mut steps = MOST_STEPS;
                let starts = text.char_indices().map(|(at, _)| at).chain([text.len()]);
                starts.into_iter().any(|at| fits(choice, &text, at, &mut steps, &mut |_, _| true))
            }
        })
    }
}

fn choice(rest: &mut Peekable<Chars<'_>>, depth: usize) -> Option<Choice> {
    let mut choice = vec![Vec::new()];
    while let Some(next) = rest.next_if(|next| *next != ')') {
        let one = |c: char| Item::OneOf { ranges: c.to_lowercase().map(|c| (c, c)).collect(), not: false };
        let item = match next {
            '|' => {
                choice.push(Vec::new());
                continue;
            }
            '.' => Item::Any,
            '^' => Item::Start,
            '$' => Item::End,
            '(' if depth < DEEPEST => {
                if rest.next_if_eq(&'?').is_some() {
                    // Capitals never count and nothing remembers what a group found, so these change nothing.
                    match (rest.next()?, rest.next_if_eq(&')')) {
                        (':', None) => {}
                        ('i', Some(_)) => continue,
                        _ => return None,
                    }
                }
                let group = self::choice(rest, depth + 1)?;
                rest.next_if_eq(&')')?;
                Item::Group(group)
            }
            '[' => set(rest)?,
            '\\' => match rest.next()? {
                c @ ('d' | 'w' | 's' | 'D' | 'W' | 'S') => {
                    Item::OneOf { ranges: class(c.to_ascii_lowercase()), not: c.is_ascii_uppercase() }
                }
                'b' => Item::Edge,
                c => one(c),
            },
            '(' | '*' | '+' | '?' => return None,
            c => one(c),
        };
        let (least, most) = match rest.next_if(|next| matches!(next, '*' | '+' | '?' | '{')) {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('{') => count(rest)?,
            Some(_) => (0, 1),
            None => (1, 1),
        };
        if (least, most) != (1, 1) {
            // To take as few as possible finds the same.
            rest.next_if_eq(&'?');
        }
        choice.last_mut()?.push(Piece { item, least, most });
    }
    Some(choice)
}

/// How often something is there: `2}`, `2,}` or `2,3}`.
fn count(rest: &mut Peekable<Chars<'_>>) -> Option<(usize, usize)> {
    let text: String = std::iter::from_fn(|| rest.next_if(|next| *next != '}')).collect();
    rest.next()?;
    let (least, most) = text.split_once(',').unwrap_or((&text, &text));
    let least = least.parse().ok()?;
    let most = if most.is_empty() { usize::MAX } else { most.parse().ok()? };
    (least <= most).then_some((least, most))
}

fn class(name: char) -> Vec<(char, char)> {
    match name {
        'd' => vec![('0', '9')],
        's' => vec![(' ', ' '), ('\t', '\t')],
        _ => vec![('a', 'z'), ('0', '9'), ('_', '_')],
    }
}

fn set(rest: &mut Peekable<Chars<'_>>) -> Option<Item> {
    let not = rest.next_if_eq(&'^').is_some();
    let mut ranges = Vec::new();
    loop {
        let from = match rest.next()? {
            ']' if !ranges.is_empty() => return Some(Item::OneOf { ranges, not }),
            '\\' => match rest.next()? {
                c @ ('d' | 'w' | 's') => {
                    ranges.extend(class(c));
                    continue;
                }
                c => c,
            },
            c => c.to_ascii_lowercase(),
        };
        let mut to = from;
        if rest.peek() == Some(&'-') {
            rest.next();
            match rest.peek()? {
                ']' => ranges.push(('-', '-')),
                _ => to = rest.next()?.to_ascii_lowercase(),
            }
        }
        ranges.push((from, to));
    }
}

/// Is asked whether the rest fits too, from a position on.
type Then<'a> = &'a mut dyn FnMut(usize, &mut usize) -> bool;

fn fits(choice: &Choice, text: &str, at: usize, steps: &mut usize, then: Then<'_>) -> bool {
    choice.iter().any(|pieces| sequence(pieces, 0, text, at, steps, then))
}

/// Whether the first piece fits after having done so `times` times, and all behind it.
fn sequence(pieces: &[Piece], times: usize, text: &str, at: usize, steps: &mut usize, then: Then<'_>) -> bool {
    let Some((piece, rest)) = pieces.split_first() else { return then(at, steps) };
    *steps = steps.saturating_sub(1);
    if *steps == 0 {
        return false;
    }
    if times < piece.most {
        let mut again = |next: usize, steps: &mut usize| {
            // Something empty would fit for ever.
            (next > at || times < piece.least) && sequence(pieces, times + 1, text, next, steps, then)
        };
        let fits = match &piece.item {
            Item::Start => at == 0 && again(at, steps),
            Item::End => at == text.len() && again(at, steps),
            Item::Edge => {
                let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                is_word(text[..at].chars().next_back()) != is_word(text[at..].chars().next()) && again(at, steps)
            }
            Item::Group(group) => fits(group, text, at, steps, &mut again),
            Item::Any => text[at..].chars().next().is_some_and(|c| again(at + c.len_utf8(), steps)),
            Item::OneOf { ranges, not } => text[at..].chars().next().is_some_and(|c| {
                ranges.iter().any(|(from, to)| (*from..=*to).contains(&c)) != *not && again(at + c.len_utf8(), steps)
            }),
        };
        if fits {
            return true;
        }
    }
    times >= piece.least && sequence(rest, 0, text, at, steps, then)
}
