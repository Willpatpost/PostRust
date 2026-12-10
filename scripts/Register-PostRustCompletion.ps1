# Dot-source for the current session. Bash and PowerShell share
# postrust-completion.txt, which the tests check against the engine-slice parser.
& {
    $modes = @{}
    $choices = @{}
    $directories = @()
    $help = @()
    $table = Join-Path $PSScriptRoot 'postrust-completion.txt'
    foreach ($row in (Get-Content -LiteralPath $table -ErrorAction Stop)) {
        $row = $row.Trim()
        if (!$row -or $row.StartsWith('#')) { continue }
        $fields = $row -split '\s+'
        switch -CaseSensitive ($fields[0]) {
            'help' { $help = @($fields | Select-Object -Skip 1) }
            'mode' { $modes[$fields[1]] = @($fields | Select-Object -Skip 2) }
            'arg' {
                if ($fields[2] -ceq 'directory') { $directories += $fields[1] }
                $choices[$fields[1]] = @($fields | Select-Object -Skip 3)
            }
            default { throw "Unknown completion table entry: $row" }
        }
    }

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
                elseif ($choices.Keys -ccontains $token) { $pending = $token }
            }
            if ($pending) {
                $expectsDirectory = $directories -ccontains $pending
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
