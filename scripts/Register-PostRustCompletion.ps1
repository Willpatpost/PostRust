# Dot-source for the current session. The tables mirror the default-feature
# engine-slice parser, and Test-PostRustCompletion.ps1 checks them for drift.
& {
    $graphics = @('--fps', '--frames', '--no-overlay', '--present', '--validation')
    $modes = [ordered]@{
        '--app' = @()
        '--benchmark-behavior' = @()
        '--benchmark-encounter' = @()
        '--benchmark-entity-scale' = @()
        '--benchmark-instrumentation' = @()
        '--benchmark-locomotion' = @()
        '--benchmark-perf-sweep' = @()
        '--benchmark-persistence' = @()
        '--benchmark-render' = @()
        '--benchmark-ripple-visibility' = @()
        '--benchmark-sustained-load' = @()
        '--combat' = $graphics
        '--combat-failure-headless' = @()
        '--combat-headless' = @()
        '--corner' = @(
            '--audio', '--behavior', '--capture-frames', '--day-night', '--fps', '--frames',
            '--free-look', '--night', '--populated', '--post', '--present', '--proxy-instanced',
            '--proxy-reference', '--ripple-decimation', '--shadows', '--sky', '--validation',
            '--weather', '--wet'
        )
        '--demo-persist' = $graphics + @(
            '--abort-after-tick', '--action-at', '--evidence-dir', '--headless',
            '--park-publication-at-tick', '--scenario', '--scenario-seed', '--soak-wall-seconds',
            '--stabilization-deadline-secs', '--ticks'
        )
        '--encounter' = $graphics + @('--hud-scale')
        '--encounter-failure-headless' = @()
        '--encounter-headless' = @()
        '--encounter-wave-failure-headless' = @()
        '--encounter-wave-headless' = @()
        '--fingerprint-selftest' = @()
        '--playable' = $graphics
        '--playable-headless' = @()
        '--player' = $graphics
        '--player-headless' = @('--script', '--ticks')
        '--render' = $graphics + @(
            '--regions', '--replace-pipelines', '--sim-budget', '--sim-near-reserve', '--simulate-resize'
        )
        '--save-selftest' = @()
        '--scene' = @('--frames', '--present', '--validation', '--wet')
        '--sim' = @('--budget', '--cadence', '--near-reserve', '--presence', '--rate', '--seed', '--ticks')
        '--soak' = @('--real')
        '--stdin' = @()
        '--sustained-load-capacity-envelope' = @()
        '--sustained-load-full-matrix' = @()
        '--window' = @('--dummy', '--frames')
    }
    $choices = @{
        '--app' = @('new', 'open', 'move')
        '--cadence' = @('irregular')
        '--fps' = @('uncapped')
        '--presence' = @('stationary', 'tour', 'walk')
        '--present' = @('auto', 'fifo', 'immediate', 'mailbox')
        '--scenario' = @('stage6-v1', 'stage6-v1-short')
        '--scene' = @('garage')
        '--script' = @('jump', 'settle', 'tour', 'walk')
        '--validation' = @('auto', 'off', 'on')
        '--weather' = @('rain')
    }
    $arguments = @(
        '--abort-after-tick', '--action-at', '--benchmark-perf-sweep', '--budget', '--capture-frames',
        '--day-night', '--demo-persist', '--evidence-dir', '--frames', '--hud-scale', '--near-reserve',
        '--park-publication-at-tick', '--rate', '--ripple-decimation', '--scenario-seed', '--seed',
        '--sim-budget', '--sim-near-reserve', '--soak', '--soak-wall-seconds',
        '--stabilization-deadline-secs', '--ticks'
    ) + @($choices.Keys)
    $help = @('--help', '-h')

    $complete = {
        param($wordToComplete, $commandAst, $cursorPosition)

        $before = @()
        $mode = $null
        $prefix = $wordToComplete
        foreach ($element in ($commandAst.CommandElements | Select-Object -Skip 1)) {
            $extent = $element.Extent
            if ($extent.StartOffset -lt $cursorPosition -and $extent.EndOffset -ge $cursorPosition) {
                if ($element -is [System.Management.Automation.Language.StringConstantExpressionAst] -and
                    $extent.EndOffset -eq $cursorPosition) {
                    $prefix = $element.Value
                } else {
                    $prefix = $extent.Text.Substring(0, $cursorPosition - $extent.StartOffset)
                }
                continue
            }

            $token = $extent.Text
            if ($element -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
                $token = $element.Value
            }
            if ($modes.Keys -ccontains $token) {
                if ($mode -and $mode -cne $token) { return }
                $mode = $token
            }
            if ($extent.EndOffset -le $cursorPosition) { $before += $token }
        }

        $expectsDirectory = $false
        $candidates = $help
        if (!$mode) {
            $candidates += @($modes.Keys)
        } elseif ($mode -ceq '--app' -and $before.Count -ge 2) {
            $expectsDirectory = $before.Count -eq 2 -and $choices['--app'] -ccontains $before[1]
            $candidates = @()
        } else {
            # Track which options already have a value before the cursor.
            $pending = $null
            foreach ($token in $before) {
                if ($pending) { $pending = $null }
                elseif ($arguments -ccontains $token) { $pending = $token }
            }
            if ($pending) {
                $expectsDirectory = $pending -cin @('--demo-persist', '--evidence-dir')
                $candidates = $choices[$pending]
            } else {
                $candidates += $modes[$mode]
            }
        }

        if ($expectsDirectory) {
            # Keep the directory literal even when a name contains PowerShell
            # wildcard characters. Enumerate only the typed parent directory.
            $onWindows = $env:OS -eq 'Windows_NT'
            $separators = if ($onWindows) { [char[]]@('/', '\') } else { [char[]]@('/') }
            $separator = [IO.Path]::DirectorySeparatorChar
            $cut = $prefix.LastIndexOfAny($separators) + 1
            if ($cut -eq 0 -and $onWindows -and $prefix -match '^[A-Za-z]:') { $cut = 2 }
            $parent = $prefix.Substring(0, $cut)
            $leaf = $prefix.Substring($cut)
            if (!$parent) { $parent = ".$separator" }
            $comparison = if ($onWindows) { 'OrdinalIgnoreCase' } else { 'Ordinal' }
            foreach ($dir in (Get-ChildItem -LiteralPath $parent -Directory -ErrorAction Ignore | Sort-Object Name)) {
                if (!$dir.Name.StartsWith($leaf, $comparison)) { continue }
                $path = $parent + $dir.Name
                if ($parent.StartsWith('~')) { $path = $dir.FullName }
                $quoted = "'" + $path.Replace("'", "''") + "'"
                [System.Management.Automation.CompletionResult]::new($quoted, $dir.Name, 'ProviderContainer', $dir.FullName)
            }
            return
        }

        foreach ($candidate in ($candidates | Sort-Object)) {
            if ($candidate.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                [System.Management.Automation.CompletionResult]::new($candidate)
            }
        }
    }.GetNewClosure()

    Register-ArgumentCompleter -Native -CommandName engine-slice, engine-slice.exe -ScriptBlock $complete
}
