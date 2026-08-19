param([string]$BaseUrl = "http://127.0.0.1:3010")

$BaseUrl = $BaseUrl.TrimEnd('/')

$failed = 0

function Check($path, $expectedStatus, $mustContain) {
    $url = "$BaseUrl$path"
    $status = curl.exe -s -o "$env:TEMP\ridgeline-smoke.out" -w "%{http_code}" $url
    $body = Get-Content "$env:TEMP\ridgeline-smoke.out" -Raw -ErrorAction SilentlyContinue
    $okStatus = $status -eq $expectedStatus
    $okBody = [string]::IsNullOrEmpty($mustContain) -or ($body -and $body.Contains($mustContain))

    if ($okStatus -and $okBody) {
        "  PASS  {0,-26} {1}" -f $path, $status
    } else {
        "  FAIL  {0,-26} got {1} expected {2}{3}" -f $path, $status, $expectedStatus, $(if (-not $okBody) { " (missing '$mustContain')" } else { "" })
        $script:failed++
    }
}

"Routes"
Check "/"            200 "Ridgeline"
Check "/about"       200 "What this is"
Check "/items/1"     200 "comments"
Check "/rss.xml"     200 "<rss"
Check "/api/health"  200 "ok"
Check "/login"       200 "Sign in"
Check "/register"    200 "Create an account"

"Guards (writes require an account)"
$anonSubmit = curl.exe -s -o NUL -w "%{http_code}" "$BaseUrl/submit"
if ($anonSubmit -eq "307") { "  PASS  /submit redirects anonymous visitors" } else { "  FAIL  /submit got $anonSubmit, expected 307"; $failed++ }
$anonPost = curl.exe -s -o NUL -w "%{redirect_url}" -X POST "$BaseUrl/submit" -H "Origin: $BaseUrl" -H "X-Forwarded-For: 198.51.100.1" -d "title=anon"
if ($anonPost -like "*/login*") { "  PASS  anonymous POST /submit redirects to login" } else { "  FAIL  anonymous POST was not redirected ($anonPost)"; $failed++ }
$anonHome = (curl.exe -s "$BaseUrl/") -join "`n"
if ($anonHome -notmatch 'aria-label="Upvote"' -and $anonHome -match 'aria-label="Sign in to vote"') {
    "  PASS  anonymous front page renders no vote control"
} else { "  FAIL  anonymous front page still renders a vote control"; $failed++ }

"Pagination (keyset, so page two must neither skip nor repeat)"
$firstPage = (curl.exe -s "$BaseUrl/") -join "`n"
$idsOf = { param($html) [regex]::Matches($html, 'href="/items/(\d+)"') | ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique }
if ($firstPage -match 'href="/\?after=([^"]+)"') {
    $secondPage = (curl.exe -s "$BaseUrl/?after=$($Matches[1])") -join "`n"
    $firstIds = & $idsOf $firstPage
    $secondIds = & $idsOf $secondPage
    $shared = @($firstIds | Where-Object { $secondIds -contains $_ })
    if ($firstIds.Count -le 30) { "  PASS  the front page is bounded ($($firstIds.Count) items)" } else { "  FAIL  front page rendered $($firstIds.Count) items"; $failed++ }
    if ($secondIds.Count -gt 0 -and $shared.Count -eq 0) { "  PASS  page two is disjoint from page one" } else { "  FAIL  page two shared $($shared.Count) item(s) with page one"; $failed++ }
} else {
    "  FAIL  no More link; seed more than 30 articles to exercise pagination"
    $failed++
}

"Error pages (must render through root_layout, not a bare status)"
Check "/no-such-page" 404 "Back to the board"
Check "/items/9999"   404 "Back to the board"

"Assets (content-hashed, served from the bundle)"
$homePage = curl.exe -s "$BaseUrl/"
if ($homePage -match '/_topcoat/assets/(tailwind-[0-9a-f]+\.css)') {
    Check "/_topcoat/assets/$($Matches[1])" 200 "--background"
} else {
    "  FAIL  stylesheet is not a bundled asset"
    $failed++
}
if ($homePage -match '/_topcoat/assets/(favicon-[0-9a-f]+\.svg)') {
    Check "/_topcoat/assets/$($Matches[1])" 200 "svg"
} else {
    "  FAIL  favicon is not a bundled asset"
    $failed++
}

"Write protection"
$origin = @("-H", "Origin: $BaseUrl")
$csrf = curl.exe -s -o NUL -w "%{http_code}" -X POST "$BaseUrl/submit" -H "Origin: https://evil.example" -d "title=csrf&author=x"
if ($csrf -eq "403") { "  PASS  cross-origin POST rejected" } else { "  FAIL  cross-origin POST got $csrf, expected 403"; $failed++ }

# validation only runs past the auth guard, so these need a real session.
# a fresh address per run, because every run spends writes from this bucket and
# a drained one would 429 the registration and leave the rest without a session.
$jar = Join-Path $env:TEMP "ridgeline-smoke-jar.txt"
if (Test-Path $jar) { Remove-Item $jar -Force }
$who = "smoke$(Get-Random -Maximum 99999999)"
$userIp = "198.51.100.$(Get-Random -Minimum 2 -Maximum 250)"
$asUser = @("-b", $jar, "-c", $jar, "-H", "X-Forwarded-For: $userIp")
$registered = curl.exe -s -o NUL -w "%{http_code}" -c $jar @origin -H "X-Forwarded-For: $userIp" -X POST "$BaseUrl/register" -d "username=$who&email=$who@example.invalid&password=a-long-enough-password"
if ($registered -eq "429") { "  FAIL  registration was rate limited; rerun in a minute"; $failed++ }

$signedIn = (curl.exe -s -b $jar "$BaseUrl/submit") -join "`n"
if ($signedIn -match "Share a link") { "  PASS  signed-in visitor reaches /submit" } else { "  FAIL  session did not reach /submit (register returned $registered)"; $failed++ }

$badUrl = curl.exe -s -o NUL -w "%{redirect_url}" -X POST "$BaseUrl/submit" @origin @asUser -d "title=t&url=javascript:alert(1)"
if ($badUrl -like "*error=invalid_url*") { "  PASS  javascript: URL rejected" } else { "  FAIL  javascript: URL not rejected ($badUrl)"; $failed++ }

$long = "x" * 400
$tooLong = curl.exe -s -o NUL -w "%{redirect_url}" -X POST "$BaseUrl/submit" @origin @asUser -d "title=$long&body=x"
if ($tooLong -like "*error=too_long*") { "  PASS  over-length title rejected" } else { "  FAIL  over-length title not rejected ($tooLong)"; $failed++ }

# a fresh address per run: a bucket left partly drained by an earlier run can
# refill mid-burst and never reach the limit
$burstIp = "203.0.113.$(Get-Random -Minimum 2 -Maximum 250)"
$limited = $false
for ($i = 0; $i -lt 20; $i++) {
    $code = curl.exe -s -o NUL -w "%{http_code}" -X POST "$BaseUrl/submit" @origin -b $jar -H "X-Forwarded-For: $burstIp" -d "title=burst$i&body=x"
    if ($code -eq "429") { $limited = $true; break }
}
if ($limited) { "  PASS  rate limit returns 429 on burst" } else { "  FAIL  rate limit never triggered"; $failed++ }
if (Test-Path $jar) { Remove-Item $jar -Force }

""
if ($failed -eq 0) { "All checks passed."; exit 0 } else { "$failed check(s) failed."; exit 1 }
