// Global test setup file for Vitest
// This file is automatically loaded before all tests

import '@testing-library/jest-dom'
import { configure } from '@testing-library/react'
import { vi, beforeEach, afterEach } from 'vitest'
import { setupTestEnvironment } from './test-utils.tsx'

// Setup global test environment
setupTestEnvironment()

// The first render in a file also loads its modules, which on a busy machine takes over the default second.
configure({ asyncUtilTimeout: 3000 })

// Additional global setup can be added here
// For example:
// - Global error handlers
// - Test timeouts
// - Common test data
// - Global test utilities

// Increase test timeout for async operations
beforeEach(() => {
  vi.resetAllMocks()
})

// Clean up after each test
afterEach(() => {
  vi.clearAllMocks()
})