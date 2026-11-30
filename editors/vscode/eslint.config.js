// Flat ESLint config, adapted from the shared web template (no Solid layer:
// this package is a Node extension).
//
// Layers (last wins):
//   1. eslint recommended + import-x             — generic bugs, import hygiene
//   2. typescript-eslint strict/stylistic (type-aware) — needs type info
//   3. perfectionist + regexp                    — opinionated consistency
//   4. @lxl66566/eslint-plugin-import-purity     — import-time side-effect policy
//   5. eslint-config-prettier                    — disable formatting conflicts
//
// Fast rule-only feedback also runs via oxlint (see .oxlintrc.json); ESLint is
// kept for the type-aware rules oxlint can't do yet.
import js from '@eslint/js';
import importPurity from '@lxl66566/eslint-plugin-import-purity';
import prettier from 'eslint-config-prettier';
import { importX } from 'eslint-plugin-import-x';
import { configs as perfectionist } from 'eslint-plugin-perfectionist';
import { configs as regexpConfigs } from 'eslint-plugin-regexp';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  {
    ignores: ['dist/**', 'node_modules/**', 'coverage/**'],
  },
  js.configs.recommended,
  importX.flatConfigs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...tseslint.configs.stylisticTypeChecked,
  perfectionist['recommended-natural'],
  regexpConfigs['flat/recommended'],
  {
    files: ['**/*.{ts,tsx,mts,cts}'],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
  },
  {
    // Import-time side effects do not exist here at all: the extension is
    // activated by the host calling `activate`, never on import.
    files: ['src/**/*.ts'],
    // Tests run on import (the entry point is a describe call).
    ignores: ['src/**/*.{test,spec}.{js,ts,tsx}'],
    plugins: { '@lxl66566/import-purity': importPurity },
    rules: {
      '@lxl66566/import-purity/no-top-level-side-effects': [
        'error',
        {
          allowedCalls: [
            // Pure JS factories.
            'Map',
            'Object.freeze',
            'Set',
            'Symbol',
            'Symbol.for',
            'URL',
            'WeakMap',
            'WeakSet',
          ],
        },
      ],
    },
  },
  // Plain JS files (like this config and esbuild.mjs) have no project type
  // info.
  {
    files: ['**/*.{js,mjs,cjs}'],
    ...tseslint.configs.disableTypeChecked,
  },
  {
    rules: {
      // --- low-value typescript-eslint rules ---
      '@typescript-eslint/no-dynamic-delete': 'off',
      '@typescript-eslint/no-empty-function': 'off',
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/no-for-in-array': 'off',
      '@typescript-eslint/no-invalid-void-type': 'off',
      '@typescript-eslint/no-non-null-assertion': 'off',
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
      '@typescript-eslint/prefer-optional-chain': 'off',
      '@typescript-eslint/require-await': 'off',
      'import-x/no-named-as-default': 'off',
      'import-x/no-unresolved': 'off',
      'no-unassigned-vars': 'off',
      'no-undef': 'off',
      // Import ordering is owned by oxfmt's built-in sortImports (run via
      // `oxfmt`, which executes *after* `eslint --fix` in the fix chain).
      // Perfectionist's sort-imports rules can conflict, so disable the
      // redundant ESLint rules; all other Perfectionist rules
      // (sort-objects, sort-object-types, …) stay.
      'perfectionist/sort-imports': 'off',
      'perfectionist/sort-named-imports': 'off',
      'prefer-const': 'error',
    },
  },
  prettier,
);
