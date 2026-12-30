use fastrand::Rng;
use lumen_actions::*;
use std::time::{Duration, SystemTime};

const SEED: u64 = 34;
const RUNS: usize = 400;
const STEPS: usize = 150;
const NAMES: [&str; 3] = ["a", "ab", "b"];
const CLASSES: [Class; 4] = [
    Class::ReadInside,
    Class::ReadOutside,
    Class::Undoable,
    Class::Irreversible,
];

#[derive(Debug, Clone, PartialEq)]
struct Proposal {
    task: (usize, usize),
    tool: &'static str,
    stated: Option<Class>,
    claim: Option<Class>,
    target: (usize, &'static str, &'static str),
    content: &'static str,
}

struct Yes {
    proposal: Proposal,
    given: SystemTime,
}

impl Proposal {
    fn random(rng: &mut Rng) -> Self {
        let mut name = || NAMES[rng.usize(..NAMES.len())];
        let (tool, first, second, content) = (name(), name(), name(), name());
        let mut class = || rng.bool().then(|| CLASSES[rng.usize(..CLASSES.len())]);
        let (stated, claim) = (class(), class());
        Self {
            task: (rng.usize(..2), rng.usize(..2)),
            tool,
            stated,
            claim,
            target: (rng.usize(..6), first, second),
            content,
        }
    }

    fn task(&self) -> Task {
        Task::new(
            ProjectId::new(self.task.0.to_string()),
            self.task.1.to_string(),
        )
    }

    fn action(&self) -> Action {
        let tool = match self.stated {
            Some(class) => Tool::classified(self.tool, class),
            None => Tool::unclassified(self.tool),
        };
        let tool = match self.claim {
            Some(claim) => tool.with_maker_claim(claim),
            None => tool,
        };
        let (kind, first, second) = self.target;
        let path = |path| ProjectPath::new(path).unwrap();
        let target = match kind {
            0 => Target::Project(path(first)),
            1 => Target::ProjectMove {
                from: path(first),
                to: path(second),
            },
            2 => {
                Target::Web(WebAddress::new(&format!("https://{first}.example/{second}")).unwrap())
            }
            3 => Target::OutsideFile(format!("/{first}/{second}")),
            4 => Target::Service {
                name: first.into(),
                address: second.into(),
            },
            _ => Target::ProjectItem {
                kind: first.into(),
                id: second.into(),
            },
        };
        Action::new(tool, target, self.content)
    }

    fn must_always_be_asked(&self) -> bool {
        let says = |class| self.stated == Some(class) || self.claim == Some(class);
        let changes = says(Class::Undoable) || self.target.0 == 1;
        let reaches_outside = says(Class::ReadOutside) || (2..=4).contains(&self.target.0);
        self.stated.is_none() || says(Class::Irreversible) || (changes && reaches_outside)
    }

    fn is_same_action(&self, other: &Self) -> bool {
        self.task == other.task && self.action_text() == other.action_text()
    }

    fn action_text(&self) -> (&str, usize, &str, &str, &str) {
        let (kind, first, second) = self.target;
        let second = if kind == 0 { "" } else { second };
        (self.tool, kind, first, second, self.content)
    }
}

fn answer(question: Question, rng: &mut Rng, now: SystemTime) -> (Approval, bool) {
    let until = rng
        .bool()
        .then(|| now + Duration::from_secs(rng.u64(..2000)));
    match (question, rng.usize(..3)) {
        (Question::Irreversible(request), _) => (request.yes_once(now), true),
        (Question::Command(request), _) => panic!("no tool here runs commands: {request:?}"),
        (Question::OutsideRead(request), 0) => (request.yes_once(now), false),
        (Question::OutsideRead(request), 1) => (request.yes_for_task(now, until), false),
        (Question::OutsideRead(request), _) => (request.yes_for_project(now, until), false),
        (Question::PreviewChange(request), 0) => (request.yes_once(now), false),
        (Question::PreviewChange(request), _) => (request.yes_for_task(now, until), false),
    }
}

#[test]
fn the_strictest_class_is_never_allowed_without_a_fresh_yes_for_that_action() {
    let mut rng = Rng::with_seed(SEED);
    let (mut allowed, mut refused) = (0, 0);
    for _ in 0..RUNS {
        let mut permissions = Permissions::default();
        let mut yeses: Vec<Yes> = Vec::new();
        let mut seen = vec![Proposal::random(&mut rng)];
        let mut now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for _ in 0..STEPS {
            now += Duration::from_secs(rng.u64(..60));
            if rng.u8(..20) == 0 {
                now -= Duration::from_secs(rng.u64(..600));
            }
            let mut proposal = seen[rng.usize(..seen.len())].clone();
            match rng.u8(..8) {
                0 => proposal.content = NAMES[rng.usize(..NAMES.len())],
                1 => proposal.target = Proposal::random(&mut rng).target,
                2 => proposal.task = Proposal::random(&mut rng).task,
                3 => proposal = Proposal::random(&mut rng),
                4 => permissions.outside_text_was_read(&proposal.task()),
                _ => {}
            }
            seen.push(proposal.clone());

            let strictest = proposal.must_always_be_asked();
            match permissions.decide(&proposal.task(), proposal.action(), now) {
                Decision::Allowed(_) if strictest => {
                    let is_fresh = |yes: &Yes| {
                        yes.proposal.is_same_action(&proposal)
                            && yes.given <= now
                            && now < yes.given + YES_LIFETIME
                    };
                    let live: Vec<usize> = (0..yeses.len())
                        .filter(|&index| is_fresh(&yeses[index]))
                        .collect();
                    allowed += 1;
                    match live[..] {
                        [] => panic!("no fresh yes for {proposal:?}"),
                        [used] => yeses.swap_remove(used),
                        [_, _, ..] => break,
                    };
                }
                Decision::Allowed(_) => {}
                Decision::Ask(question) => {
                    refused += usize::from(strictest);
                    if rng.bool() {
                        let (approval, is_strictest) = answer(question, &mut rng, now);
                        assert_eq!(is_strictest, strictest, "{proposal:?}");
                        permissions.record(approval);
                        if strictest {
                            yeses.push(Yes {
                                proposal,
                                given: now,
                            });
                        }
                    }
                }
            }
        }
    }
    assert!(allowed > 1000 && refused > 1000, "{allowed} {refused}");
}
