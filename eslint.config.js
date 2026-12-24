import js from "@eslint/js";
import reactHooks from "eslint-plugin-react-hooks";
import { defineConfig, globalIgnores } from "eslint/config";
import tseslint from "typescript-eslint";

export default defineConfig([
  globalIgnores(["dist", "target", "src-tauri/gen"]),
  js.configs.recommended,
  {
    files: ["**/*.{ts,tsx}"],
    extends: [tseslint.configs.recommendedTypeChecked, reactHooks.configs.flat.recommended],
    languageOptions: { parserOptions: { projectService: true } },
  },
  {
    files: ["scripts/**/*.mjs"],
    languageOptions: { globals: { AbortSignal: "readonly", Buffer: "readonly", console: "readonly", fetch: "readonly", process: "readonly" } },
  },
  {
    files: ["tests/fixtures/**/*.js"],
    languageOptions: { sourceType: "commonjs", globals: { __dirname: "readonly", process: "readonly", require: "readonly" } },
  },
  {
    // Names come from other programs, so they must never be treated as HTML.
    files: ["ui/**/*.tsx"],
    rules: {
      "no-restricted-syntax": [
        "error",
        {
          selector: "JSXAttribute[name.name='dangerouslySetInnerHTML']",
          message: "Show names as plain text, never as HTML.",
        },
      ],
    },
  },
]);
