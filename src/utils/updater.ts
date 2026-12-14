import type { RustCrateFile } from '../core/types';

export interface SyncFilePlanItem {
  path: string;
  content: string;
  action: 'create' | 'update' | 'skip_unchanged' | 'skip_config';
}

export function planFolderSyncFiles(
  existingContents: Record<string, string | undefined>,
  nextFiles: RustCrateFile[],
  overwriteConfig = false
): SyncFilePlanItem[] {
  return nextFiles.map((file) => {
    const prev = existingContents[file.path];
    if (file.path === 'hyperclick.toml' && prev !== undefined && !overwriteConfig) {
      return { path: file.path, content: file.content, action: 'skip_config' };
    }
    if (prev === file.content) {
      return { path: file.path, content: file.content, action: 'skip_unchanged' };
    }
    return {
      path: file.path,
      content: file.content,
      action: prev === undefined ? 'create' : 'update',
    };
  });
}

function toUtf8Base64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = '';
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

export interface PowerShellUpdaterOptions {
  overwriteConfig?: boolean;
  autoLaunch?: boolean;
}

export function generatePowerShellUpdateScript(
  files: RustCrateFile[],
  options: PowerShellUpdaterOptions = {}
): string {
  const { overwriteConfig = false, autoLaunch = true } = options;

  const lines: string[] = [
    '$ErrorActionPreference = "Stop"',
    'Write-Host "Updating HyperClick crate in place (preserving target/ build cache)..." -ForegroundColor Cyan',
    'Get-Process -Name "hyperclick" -ErrorAction SilentlyContinue | Stop-Process -Force',
    'Start-Sleep -Milliseconds 150',
    'if ((Split-Path -Leaf (Get-Location)) -ne "hyperclick" -and (Test-Path ".\\hyperclick\\Cargo.toml")) { Set-Location ".\\hyperclick" }',
    '$files = @{',
  ];

  for (const file of files) {
    lines.push(`  "${file.path}" = "${toUtf8Base64(file.content)}"`);
  }

  lines.push('}');
  lines.push(`$overwriteConfig = $${overwriteConfig ? 'true' : 'false'}`);
  lines.push('foreach ($rel in $files.Keys) {');
  lines.push('  if ($rel -eq ".github/workflows/release.yml") {');
  lines.push('    $repoParent = Split-Path -Parent (Get-Location)');
  lines.push('    if ($repoParent -and (Test-Path (Join-Path $repoParent ".git"))) {');
  lines.push('      $full = Join-Path $repoParent $rel');
  lines.push('    } else { continue }');
  lines.push('  } else {');
  lines.push('    $full = Join-Path (Get-Location) $rel');
  lines.push('  }');
  lines.push('  if ($rel -eq "hyperclick.toml" -and (Test-Path $full) -and -not $overwriteConfig) { continue }');
  lines.push('  $dir = Split-Path -Parent $full');
  lines.push('  if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }');
  lines.push('  $text = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($files[$rel]))');
  lines.push('  $utf8NoBom = New-Object System.Text.UTF8Encoding($false)');
  lines.push('  if ((Test-Path $full) -and ([System.IO.File]::ReadAllText($full, $utf8NoBom) -ceq $text)) { continue }');
  lines.push('  [System.IO.File]::WriteAllText($full, $text, $utf8NoBom)');
  lines.push('  Write-Host "  Updated $rel" -ForegroundColor DarkCyan');
  lines.push('}');
  lines.push('foreach ($p in @("C:\\Program Files\\Rust stable GNU 1.100\\bin", "C:\\w64devkit\\bin")) { if ((Test-Path $p) -and -not ($env:Path -like "*$p*")) { $env:Path = "$p;$env:Path" } }');
  lines.push('if (-not $env:RUSTFLAGS -and ((rustc -vV) -join "`n") -match "windows-gnu") { $env:RUSTFLAGS = "-C link-self-contained=yes" }');
  lines.push('cargo build --release');
  lines.push('if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }');
  if (autoLaunch) {
    lines.push('Write-Host "Launching updated HyperClick..." -ForegroundColor Green');
    lines.push('Start-Process ".\\target\\release\\hyperclick.exe"');
  } else {
    lines.push('Write-Host "Done! Built .\\target\\release\\hyperclick.exe" -ForegroundColor Green');
  }

  return lines.join('\n');
}
