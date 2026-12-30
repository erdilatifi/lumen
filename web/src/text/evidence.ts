export const COMPARE = {
  then: "Then",
  now: "Now",
  oldGone: "The old text is no longer stored.",
  passageGone: "This passage is no longer there.",
};

export const ANSWER_CHANGE = {
  inChat: "This answer is part of a chat. Ask again there to update it.",
  update: "Update this answer",
  newer: (day: string) => `Newer answer from ${day}`,
  unknown: "Lumen could not find out whether the sources changed. The checks shown are from the time the answer was written.",
  section: "Changed sources",
  changed: (sentences: number, day: string) => `The sources of ${sentences === 1 ? "1 sentence" : `${sentences} sentences`} changed since ${day}`,
  from: (day: string) => `Answer from ${day}`,
};
