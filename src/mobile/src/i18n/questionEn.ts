import type { questionZh } from "./questionZh.ts";

export const questionEn: Record<keyof typeof questionZh, string> = {
  questionExpandToAnswer: "View full question to answer",
  questionSubmit: "Send answer",
  questionSubmitProgress: "Answered {done} of {total}",
  questionMultiHint: "Select one or more",
  questionCustomPlaceholder: "Or type your own answer",
  questionCustomOnlyPlaceholder: "Type your answer",
  questionCustomLabel: "Custom answer",
  questionStep: "Question {n} of {total}",
  questionNotGranted: "Approval permission isn't enabled yet: open Fuyu on your computer → Settings → Plugins → Phone remote → Details and turn on Allow & deny.",
  questionAlreadyAnswered: "This question was already answered elsewhere.",
  questionExpired: "This question is no longer waiting for an answer.",
  questionAnswerIncomplete: "Please answer every question before sending.",
  biometricPromptAnswer: "Verify to send your answer",
  a11yQuestionSubmit: "Send answer",
};
