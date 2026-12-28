$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Register-PostRustCompletion.ps1')

function Complete-Line([string] $line, [int] $cursor = $line.Length) {
    [System.Management.Automation.CommandCompletion]::CompleteInput($line, $cursor, $null)
}

function Assert-Candidates([string] $line, [string[]] $expected, [int] $cursor = $line.Length) {
    $actual = @((Complete-Line $line $cursor).CompletionMatches |
        Where-Object ResultType -NotIn ProviderContainer, ProviderItem |
        ForEach-Object CompletionText | Sort-Object)
    if (($actual -join '|') -cne (($expected | Sort-Object) -join '|')) {
        throw "'$line' at ${cursor}: expected [$($expected -join ', ')] but completed [$($actual -join ', ')]."
    }
}

$sourceDir = Join-Path $PSScriptRoot '../crates/engine-slice/src'
$main = Get-Content -Raw -LiteralPath (Join-Path $sourceDir 'main.rs')

function Read-Function([string] $name) {
    $function = [regex]::Match($main, "(?ms)^fn $name\(.*?^}")
    if (!$function.Success) { throw "Review completion against the parser: could not find $name." }
    $function.Value
}

function Read-Literals([string] $source, [string] $pattern) {
    [regex]::Matches($source, $pattern) | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique
}

# Read modes and per-mode flags from the parser so new or removed flags
# fail this test even if the script's own table and the documentation agree.
$modes = @(Read-Literals (Read-Function 'mode_keyword') '"(--[a-z-]+)"')
$help = @('--help', '-h')
Assert-Candidates 'engine-slice ' ($help + $modes)
$parsers = @{
    '--combat' = 'parse_graphics_options'
    '--corner' = 'parse_corner'
    '--demo-persist' = 'parse_demo_persist'
    '--encounter' = 'parse_encounter'
    '--playable' = 'parse_graphics_options'
    '--player' = 'parse_graphics_options'
    '--player-headless' = 'parse_player_headless'
    '--render' = 'parse_render'
    '--replay-batch' = 'parse_batch_mode'
    '--replay-record' = 'parse_package_mode'
    '--replay-seek' = 'parse_seek_mode'
    '--replay-timeline' = 'parse_timeline_mode'
    '--replay-verify' = 'parse_package_mode'
    '--scene' = 'parse_scene'
    '--sim' = 'parse_sim'
    '--soak' = 'parse_soak'
    '--window' = 'parse_window'
    '--workflow-strip' = 'parse_strip_mode'
}
$samples = @{
    '--benchmark-perf-sweep' = 'baseline-1 '
    '--demo-persist' = '.\Campaign '
    '--replay-batch' = 'pkg '
    '--replay-record' = 'pkg '
    '--replay-seek' = 'pkg 105 '
    '--replay-timeline' = 'pkg '
    '--replay-verify' = 'pkg '
    '--scene' = 'garage '
    '--soak' = '1 '
    '--workflow-strip' = 'pkg '
}
$dispatch = Read-Function 'parse_command'
foreach ($mode in $modes) {
    if ($mode -ceq '--app') { continue }
    $expected = $help
    if ($parsers.Contains($mode)) {
        $expected += @(Read-Literals (Read-Function $parsers[$mode]) '(?m)^\s*(?:\|\s+)?"(--[a-z-]+)"\s*(?==>|\r?$)' |
            Where-Object { $_ -cne $mode })
    } elseif ($mode -cne '--benchmark-perf-sweep' -and
        $dispatch -cnotmatch ('(?ms)^\s*"' + [regex]::Escape($mode) + '"\s*=>\s*(?:{\s*)?no_option_mode\(')) {
        throw "Review completion against the dispatch for $mode."
    }
    Assert-Candidates "engine-slice $mode $($samples[$mode])" $expected
}

$presentation = Get-Content -Raw -LiteralPath (Join-Path $sourceDir 'presentation_options.rs')
$scenarios = Get-Content -Raw -LiteralPath (Join-Path $sourceDir 'soak_scenario.rs')
$player = Get-Content -Raw -LiteralPath (Join-Path $sourceDir 'player_demo.rs')
$project = Get-Content -Raw -LiteralPath (Join-Path $sourceDir 'project_cli.rs')
Assert-Candidates 'engine-slice --app ' (Read-Literals $project '(?m)^\s*\("([a-z-]+)", \[')
Assert-Candidates 'engine-slice --sim --presence ' (Read-Literals (Read-Function 'parse_presence') '"([a-z-]+)" =>')
$presentArms = (Read-Literals $presentation '(?m)^\s*(.+?) => Some\(PresentModePreference::') -join ' '
Assert-Candidates 'engine-slice --render --present ' (Read-Literals $presentArms '"([a-z-]+)"')
Assert-Candidates 'engine-slice --render --validation ' (Read-Literals $presentation '"([a-z-]+)" => Some\(ValidationPreference::')
Assert-Candidates 'engine-slice --demo-persist campaign --scenario ' (Read-Literals $scenarios '"([a-z0-9-]+)" => Ok\(SoakScenarioId::')
Assert-Candidates 'engine-slice --player-headless --script ' (Read-Literals $player '"([a-z-]+)" => Some\(HeadlessScript::')
Assert-Candidates 'engine-slice --scene ' (Read-Literals (Read-Function 'parse_scene') 'if scene != "([a-z-]+)"')
Assert-Candidates 'engine-slice --corner --populated --weather ' (Read-Literals (Read-Function 'parse_corner') 'weather_type != "([a-z-]+)"')
Assert-Candidates 'engine-slice --render --fps ' (Read-Literals (Read-Function 'parse_fps') 'if value == "([a-z-]+)"')
Assert-Candidates 'engine-slice --sim --cadence ' (Read-Literals (Read-Function 'parse_sim') 'if value == "([a-z-]+)"')

# Match and replace the word under the cursor, leaving later arguments alone.
Assert-Candidates 'engine-slice --sim --ticks ' @()
Assert-Candidates 'engine-slice --sim --pr' @('--presence')
Assert-Candidates 'engine-slice --render --present m' @('mailbox')
$exe = [IO.Path]::Combine('.', 'target', 'debug', 'engine-slice.exe')
Assert-Candidates "$exe --sim --presence t" @('tour')
Assert-Candidates "& '$exe' --sim --presence t" @('tour')
$line = 'engine-slice --sim --presence tx --ticks 10'
$cursor = $line.IndexOf('tx ') + 1
Assert-Candidates $line @('tour') $cursor
$edit = Complete-Line $line $cursor
$replaced = $line.Remove($edit.ReplacementIndex, $edit.ReplacementLength).Insert($edit.ReplacementIndex, 'tour')
if ($replaced -cne 'engine-slice --sim --presence tour --ticks 10') {
    throw "Completion changed the wrong span: $replaced"
}

# Round-trip quoted completion text through PowerShell's parser. A bracket
# in the typed prefix is a literal, and directory completion skips files.
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('postrust-completion-' + [guid]::NewGuid())
[IO.Directory]::CreateDirectory($scratch) | Out-Null
Push-Location -LiteralPath $scratch
try {
    $dir = "[pilot's files]"
    [IO.Directory]::CreateDirectory((Join-Path $scratch $dir)) | Out-Null
    [IO.File]::WriteAllText((Join-Path $scratch '[pilot-file]'), '')
    foreach ($line in @(
        'engine-slice --demo-persist [pi',
        'engine-slice --app open "[pi',
        "engine-slice --app move '[pilot''s f",
        'engine-slice --demo-persist campaign --evidence-dir [pi'
    )) {
        $results = (Complete-Line $line).CompletionMatches
        if ($results.Count -ne 1 -or $results[0].ResultType -ne 'ProviderContainer') {
            throw "Expected one literal directory completion for '$line'."
        }
        $replacement = $results[0].CompletionText
        $ast = [System.Management.Automation.Language.Parser]::ParseInput(
            "engine-slice $replacement", [ref] $null, [ref] $null
        )
        $literal = $ast.EndBlock.Statements[0].PipelineElements[0].CommandElements[1]
        if ($literal -isnot [System.Management.Automation.Language.StringConstantExpressionAst] -or
            (Get-Item -LiteralPath $literal.Value).Name -cne $dir) {
            throw "The completed argument did not round-trip to the literal directory: $replacement"
        }
    }
} finally {
    Pop-Location
    [IO.File]::Delete((Join-Path $scratch '[pilot-file]'))
    [IO.Directory]::Delete((Join-Path $scratch "[pilot's files]"))
    [IO.Directory]::Delete($scratch)
}

"PostRust workbench completion passed on PowerShell $($PSVersionTable.PSVersion)."
