import js from "@eslint/js";
import hooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["**/dist", "target", "src-tauri/gen", "node_modules", "release"] },
  js.configs.recommended,
  tseslint.configs.strict,
  hooks.configs.flat.recommended,
  // `invoke<void>()` is how Tauri describes a command without an answer.
  { rules: { "@typescript-eslint/no-invalid-void-type": "off" } },
  { files: ["**/*.js", "**/*.mjs"], rules: { "no-undef": "off" } },
);
