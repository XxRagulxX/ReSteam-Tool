import { dirname } from 'path'
import { fileURLToPath } from 'url'
import { FlatCompat } from '@eslint/eslintrc'
import js from '@eslint/js'
import typescriptParser from '@typescript-eslint/parser'
import i18nextPlugin from 'eslint-plugin-i18next'
import reactPlugin from 'eslint-plugin-react'
import reactHooksPlugin from 'eslint-plugin-react-hooks'
import unusedImports from 'eslint-plugin-unused-imports'

const __filename = fileURLToPath(import.meta.url)
const __dirname = dirname(__filename)

const compat = new FlatCompat({
  baseDirectory: __dirname,
  recommendedConfig: js.configs.recommended,
})

const config = [
  {
    ignores: [
      'dist/**/*',
      'node_modules/**/*',
      'src-tauri/**/*',
      '*.d.ts',
      '.next/**/*',
      'out/**/*',
    ],
  },
  ...compat.extends('plugin:@typescript-eslint/recommended'),
  {
    plugins: {
      'unused-imports': unusedImports,
      'react': reactPlugin,
      'react-hooks': reactHooksPlugin,
    },
    languageOptions: {
      parser: typescriptParser,
      parserOptions: {
        ecmaVersion: 'latest',
        sourceType: 'module',
      },
    },
    rules: {
      'strict': 'error',
      '@typescript-eslint/no-inferrable-types': 'error',
      'no-restricted-syntax': [
        'error',
        {
          selector: 'VariableDeclarator > ArrowFunctionExpression > TSTypeAnnotation',
          message:
            'Do not use explicit return types on arrow functions. Rely on TypeScripts inference.',
        },
        {
          selector: 'FunctionDeclaration > TSTypeAnnotation',
          message: 'Do not use explicit return types on function declarations.',
        },
      ],
      '@typescript-eslint/no-unused-vars': 'off',
      'unused-imports/no-unused-imports': 'error',
      'unused-imports/no-unused-vars': [
        'error',
        {
          varsIgnorePattern: '^_',
          argsIgnorePattern: '^_',
          ignoreRestSiblings: true,
          args: 'none',
        },
      ],
      '@typescript-eslint/consistent-type-imports': [
        'error',
        {
          prefer: 'type-imports',
        },
      ],
      '@typescript-eslint/consistent-type-definitions': ['error', 'interface'],
      'react/no-unescaped-entities': 'error',
      'react/jsx-key': 'error',
      'react/jsx-no-duplicate-props': 'error',
      'react-hooks/rules-of-hooks': 'error',
      'react-hooks/exhaustive-deps': 'error',
      'react/jsx-uses-react': 'error',
      'react/jsx-uses-vars': 'error',
      'react/self-closing-comp': 'error',
      'react/no-array-index-key': 'error',
      'react/jsx-no-useless-fragment': 'error',
      'react/jsx-pascal-case': 'error',
      'react/jsx-curly-brace-presence': [
        'warn',
        {
          props: 'never',
          children: 'never',
        },
      ],
      'react/jsx-fragments': ['error', 'syntax'],
      'no-multiple-empty-lines': 'warn',
      'no-unreachable': 'error',
      'no-sync': 'error',
      'prefer-const': 'error',
      'eqeqeq': ['error', 'always'],
      'no-console': [
        'error',
        {
          allow: ['error', 'debug', 'warn'],
        },
      ],
      'quotes': ['warn', 'single', { avoidEscape: true }],
      'object-shorthand': ['warn', 'always'],
      '@typescript-eslint/triple-slash-reference': 'off',
    },
    settings: {
      react: {
        version: 'detect',
      },
    },
  },
  {
    files: ['src/**/*.{ts,tsx}'],
    plugins: {
      i18next: i18nextPlugin,
    },
    rules: {
      'i18next/no-literal-string': [
        'error',
        {
          words: {
            exclude: [
              'Steam Game Idler', // Brand name
              'PRO', // Subscription model name
              'beta', // Beta feature badge
              '^[\\s:/%$—•◯[\\]-]+$', // Punctuation and symbol-only
            ],
          },
        },
      ],
    },
  },
]

export default config
