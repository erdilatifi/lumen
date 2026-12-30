import js from "@eslint/js";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import globals from "globals";
import tseslint from "typescript-eslint";

const inSrcText = "Put screen text in src/text.";
const namedText = "JSXAttribute[name.name=/^(aria-label|alt|caption|hint|label|placeholder|title)$/]";
const screenText = [
  "JSXElement:not([openingElement.name.name='code']) > JSXText[value=/[A-Za-z]/]",
  `${namedText} Literal[value=/[A-Za-z]/]`,
  `${namedText} TemplateElement[value.raw=/[A-Za-z]/]`,
  "JSXElement > JSXExpressionContainer > Literal[value=/[A-Za-z]/]",
  "JSXElement > JSXExpressionContainer > ConditionalExpression > Literal[value=/[A-Za-z]/]",
  "JSXElement > JSXExpressionContainer > TemplateLiteral > TemplateElement[value.raw=/[A-Za-z]/]",
].map((selector) => ({ selector, message: inSrcText }));

export default tseslint.config(
  { ignores: ["dist", "src/api/schema.d.ts", "public"] },
  {
    extends: [js.configs.recommended, ...tseslint.configs.strict],
    files: ["**/*.{ts,tsx}"],
    languageOptions: { ecmaVersion: 2022, globals: globals.browser },
    plugins: { "react-hooks": reactHooks, "react-refresh": reactRefresh },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": ["warn", { allowConstantExport: true }],
      "@typescript-eslint/no-non-null-assertion": "off",
      "@typescript-eslint/no-unused-vars": ["error", { ignoreRestSiblings: true }],
    },
  },
  {
    files: [
      "src/components/agent-folder.tsx",
      "src/components/agent-switch.tsx",
      "src/components/answer.tsx",
      "src/components/connect-model.tsx",
      "src/components/conversation/agent-task.tsx",
      "src/components/conversation/composer.tsx",
      "src/components/conversation/list.tsx",
      "src/components/conversation/message.tsx",
      "src/components/usage-card.tsx",
      "src/screens/ask.tsx",
      "src/screens/settings.tsx",
      "src/screens/knowledge.tsx",
      "src/screens/corpus.tsx",
      "src/screens/certify.tsx",
      "src/screens/lab.tsx",
      "src/screens/observatory.tsx",
      "src/observatory/controls.tsx",
      "src/components/corpus-field.tsx",
      "src/components/chunk-viewer.tsx",
      "src/components/charts.tsx",
      "src/components/waterfall.tsx",
      "src/components/rank-flow.tsx",
      "src/components/search-hits.tsx",
      "src/components/span-picker.tsx",
      "src/components/exact.tsx",
      "src/components/trace-drawer.tsx",
      "src/components/verdict.tsx",
      "src/components/backup-card.tsx",
      "src/components/conversation/copy-button.tsx",
      "src/components/conversation/sources.tsx",
      "src/components/conversation/used-memories.tsx",
      "src/components/create-collection.tsx",
      "src/components/evidence/answer-change.tsx",
      "src/components/evidence/compare.tsx",
      "src/components/go-back-card.tsx",
      "src/components/help-answers.tsx",
      "src/components/ingest-progress.tsx",
      "src/components/key-prompt.tsx",
      "src/components/other-programs.tsx",
      "src/components/share-card.tsx",
      "src/components/starter-files.tsx",
      "src/components/starter-form.tsx",
      "src/components/upload-drop.tsx",
      "src/components/ui/sheet.tsx",
      "src/observatory/learn-panel.tsx",
      "src/observatory/mode-empty.tsx",
      "src/observatory/scene.tsx",
      "src/screens/memory.tsx",
      "src/screens/review.tsx",
      "src/screens/share.tsx",
    ],
    rules: { "no-restricted-syntax": ["error", ...screenText] },
  },
);
