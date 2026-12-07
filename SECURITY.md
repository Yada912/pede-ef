# Security Policy

## Supported Versions

| Version | Supported          |
| ------- | ------------------ |
| 0.1.x   | :white_check_mark: |

## Scope & Architecture Notes

- **Untrusted PDFs**: `pede-ef` memory-maps local PDFs (`memmap2`) and parses structures with `lopdf` and `pdfium`. Malformed PDFs should fail gracefully without panicking or corrupting files on disk.
- **Atomic Writes**: File saves (`save_in_place`, `save_as_duplicate_and_switch`, `.pedeef` project snapshots) stage writes to temporary files before atomically renaming.
- **MCP Server (`--mcp`)**: Runs strictly over local `stdio` without opening network sockets; only accesses filesystem paths explicitly requested by the connected client.

## Reporting a Vulnerability

Please report security issues privately using [GitHub Security Advisories](https://github.com/Yada912/pede-ef/security/advisories/new) instead of opening a public issue. Include:

1. A description of the vulnerability and affected crate/component.
2. Steps to reproduce or a minimal proof-of-concept PDF/input (if applicable).
3. Your environment (OS, toolchain/release edition).
