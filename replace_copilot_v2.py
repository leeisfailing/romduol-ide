#!/usr/bin/env python3
"""
Replace remaining Romduol references with Romduol across all files.
"""

import os
import re
import sys

# Replacement patterns - order matters (more specific first)
REPLACEMENTS = [
    (r'\bGitHub Romduol\b', 'Romduol AI'),
    (r'\bCopilot\b', 'Romduol'),
    (r'\bcopilot\b', 'romduol'),
]

# Directories to skip
SKIP_DIRS = {
    '.git', 'node_modules', 'target', 'dist', '__pycache__',
    '.vscode-test', 'out', 'out-vscode-min', 'out-vscode-web'
}

# File extensions to process
PROCESS_EXTENSIONS = {
    '.md', '.txt', '.json', '.jsonc', '.ts', '.js', '.rs', '.yml', '.yaml',
    '.tsx', '.jsx', '.py', '.sh', '.bat', '.ps1', '.css', '.scss', '.html',
    '.xml', '.toml', '.ini', '.cfg', '.conf', '.properties', '.gradle',
    '.kt', '.swift', '.go', '.java', '.cpp', '.h', '.hpp', '.c', '.cs',
    '.rb', '.php', '.pl', '.lua', '.r', '.scala', '.clj', '.fs', '.vb',
    '.dockerfile', '.dockerignore', '.gitignore', '.gitattributes', '.editorconfig',
    '.eslintrc', '.prettierrc', '.babelrc', '.nvmrc', '.tool-versions',
    '.iss', '.isl', '.nsh', '.nsi', '.lock', '.toml', '.cfg', '.plist', '.adml', '.cmd', '.sh'
}

# Files to skip entirely
SKIP_FILES = {
    'package-lock.json', 'yarn.lock', 'pnpm-lock.yaml', 'Cargo.lock',
    'composer.lock', 'Gemfile.lock', 'poetry.lock', 'uv.lock'
}

# Files without extension to process (eslint config files, etc.)
PROCESS_NO_EXT = {
    '.eslint-allowed-bracket-notation-files',
    '.eslint-allowed-javascript-files',
    '.eslint-ignore',
    '.eslint-plugin-local',
    '.prettierrc',
    '.babelrc',
    '.eslintrc',
    'Dockerfile',
    'Makefile',
    'CMakeLists.txt',
    'README',
    'LICENSE',
    'CHANGELOG',
    '.gitignore',
    '.vscode',
    'Cargo.lock',
    'launch.json',
    'settings.json',
    'tasks.json',
    '.moduleignore',
    'mobilePolicy.json',
    'i18n.resources.json',
    'CONTRIBUTING.md',
    'REQUIREMENTS.md',
    'SHIM_POST_INSTALL.md',
    'CODENOTIFY',
    'Cargo.toml',
    'cargo-section4.test.ts',
    'platform-binary.test.ts',
    'scan-licenses.ts',
    'testCheckpointTemplates.test.ts',
    'testAgentHostE2EStartup.test.ts',
    'detectChanges.test.ts',
    'applySdkCanaryOverride.test.ts',
    'agentHostTestSelection.test.ts',
    'romduol.test.ts',
    'extensions.test.ts',
    'changedFiles.test.ts',
    'cloudSandbox.test.ts',
    'dependencies.test.ts',
    'detectMissingCaches.test.ts',
    'npmPackage.test.ts',
    'pnpmLock.test.ts',
    'policyConversion.test.ts',
    'testCheckpoint.test.ts',
    'universalApp.test.ts',
    'workspaceImage.test.ts',
    'build-fast.test.ts',
    'build-fast.ts',
    'agent_certificate.rs',
    'args.rs',
    'app.rs',
    'candidate.rs',
    'install.rs',
    'invocation.rs',
    'legacy.rs',
    'lib.rs',
    'main.rs',
    'policy.rs',
    'runtime.rs',
    'mod.rs',
    'windows.rs',
    'conpty.rs',
    'npm-wrapper.cmd',
    'posix-launcher.sh'
}

def should_process_file(filepath):
    """Check if a file should be processed."""
    filename = os.path.basename(filepath)
    if filename in SKIP_FILES:
        return False

    # Process ALL text files - check if it's a text file by trying to read it
    # Skip binary files by checking common binary extensions
    _, ext = os.path.splitext(filepath)
    binary_exts = {'.exe', '.dll', '.so', '.dylib', '.bin', '.dat', '.db', '.sqlite',
                   '.pyc', '.pyo', '.pyd', '.class', '.jar', '.war', '.ear', '.zip',
                   '.tar', '.gz', '.tgz', '.rar', '.7z', '.png', '.jpg', '.jpeg',
                   '.gif', '.bmp', '.ico', '.tiff', '.webp', '.woff', '.woff2',
                   '.ttf', '.eot', '.otf', '.mp3', '.mp4', '.wav', '.avi', '.mov',
                   '.pdf', '.doc', '.docx', '.xls', '.xlsx', '.ppt', '.pptx'}

    if ext.lower() in binary_exts:
        return False

    # Process everything else (text files)
    return True

def should_skip_dir(dirname):
    """Check if a directory should be skipped."""
    # Don't skip .github directory as it contains important config files
    if dirname == '.github':
        return False
    return dirname in SKIP_DIRS or dirname.startswith('.')

def process_file(filepath, stats):
    """Process a single file for replacements."""
    try:
        with open(filepath, 'r', encoding='utf-8', errors='ignore') as f:
            content = f.read()
    except Exception as e:
        print(f"Error reading {filepath}: {e}")
        return

    original_content = content
    total_replacements = 0

    for pattern, replacement in REPLACEMENTS:
        matches = list(re.finditer(pattern, content))
        if matches:
            count = len(matches)
            content = re.sub(pattern, replacement, content)
            total_replacements += count
            stats['total_matches'] += count
            stats['pattern_counts'][pattern] = stats['pattern_counts'].get(pattern, 0) + count

    if total_replacements > 0:
        try:
            with open(filepath, 'w', encoding='utf-8') as f:
                f.write(content)
            stats['files_modified'] += 1
            stats['total_replacements'] += total_replacements
            print(f"Modified: {filepath} ({total_replacements} replacements)")
        except Exception as e:
            print(f"Error writing {filepath}: {e}")

def main():
    root = r"C:\Users\kiml8\Desktop\Cam Studio Code"

    stats = {
        'files_scanned': 0,
        'files_modified': 0,
        'total_replacements': 0,
        'total_matches': 0,
        'pattern_counts': {}
    }

    print("Starting Romduol -> Romduol replacement (pass 2)...")

    for dirpath, dirnames, filenames in os.walk(root):
        # Filter out skip directories
        dirnames[:] = [d for d in dirnames if not should_skip_dir(d)]

        for filename in filenames:
            filepath = os.path.join(dirpath, filename)
            stats['files_scanned'] += 1

            if should_process_file(filepath):
                process_file(filepath, stats)

            # Progress indicator
            if stats['files_scanned'] % 1000 == 0:
                print(f"Scanned {stats['files_scanned']} files...")

    print("\n=== SUMMARY ===")
    print(f"Files scanned: {stats['files_scanned']}")
    print(f"Files modified: {stats['files_modified']}")
    print(f"Total replacements: {stats['total_replacements']}")
    print(f"Total pattern matches: {stats['total_matches']}")
    print("\nPer-pattern counts:")
    for pattern, count in sorted(stats['pattern_counts'].items(), key=lambda x: -x[1]):
        print(f"  {pattern}: {count}")

if __name__ == '__main__':
    main()