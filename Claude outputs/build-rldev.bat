@echo off
setlocal EnableExtensions

REM RLdev2026-Go command line tools build script.
REM Native Windows builds produce bin\kprl16.exe, bin\rlc2026.exe, bin\rlxml.exe, bin\vaconv.exe and bin\rlsave.exe.
REM Windows builds also produce bin\reallive-debug-launcher-v2.exe as a 32-bit helper for RealLive.
REM
REM kprl and rlc share the Go workspace (go.work) at the repo root. rlxml and
REM vaconv are separate modules deliberately left OUT of go.work -- each has
REM its own dependency graph, and merging them in forces Go to resolve every
REM workspace member's dependencies together for any build in that workspace,
REM which can trigger unnecessary network fetches. They are built with
REM GOWORK=off from inside their own module directory instead.
REM
REM A single tool failing (e.g. vaconv's GitHub-hosted audio codec deps being
REM unreachable) does not stop the rest -- the script builds everything it
REM can and reports which tools failed at the end.

set "ROOT=%~dp0"
set "ROOT=%ROOT:~0,-1%"
set "OUTDIR=%OUTDIR%"
if "%OUTDIR%"=="" set "OUTDIR=%ROOT%\bin"
set "GOCACHE=%GOCACHE%"
if "%GOCACHE%"=="" set "GOCACHE=%ROOT%\.gocache"
set "GOTMPDIR=%GOTMPDIR%"
if "%GOTMPDIR%"=="" set "GOTMPDIR=%ROOT%\.gotmp"
set "GOOS=%GOOS%"
if "%GOOS%"=="" for /f "delims=" %%i in ('go env GOOS') do set "GOOS=%%i"
set "GOARCH=%GOARCH%"
if "%GOARCH%"=="" for /f "delims=" %%i in ('go env GOARCH') do set "GOARCH=%%i"
set "EXT="
if /I "%GOOS%"=="windows" set "EXT=.exe"
set "BUILD_STATUS=0"

where go >nul 2>nul
if errorlevel 1 (
    echo Go is required. Install Go 1.22 or newer, then run this script again.
    exit /b 1
)

if not exist "%OUTDIR%" mkdir "%OUTDIR%"
if not exist "%GOCACHE%" mkdir "%GOCACHE%"
if not exist "%GOTMPDIR%" mkdir "%GOTMPDIR%"

REM Some checkouts of this repo carry a go.work that also lists the GUI
REM frontend modules ("GUI Sources" / "GUI Sources-Linux", used only by
REM Build.sh/build.bat via `wails build`). This script only ever builds the
REM CLI tools, and a go.work entry pointing at a directory that isn't present
REM on disk makes EVERY "go" command in this workspace fail immediately
REM ("cannot load module ... open ...\go.mod: The system cannot find the
REM path specified"), before any tool gets built. Drop those entries here if
REM their directory is missing so the CLI build always works regardless of
REM whether this checkout includes the GUI source.
if exist "%ROOT%\go.work" (
    if not exist "%ROOT%\GUI Sources\go.mod" (
        pushd "%ROOT%"
        go work edit -dropuse="GUI Sources" >nul 2>nul
        popd
    )
    if not exist "%ROOT%\GUI Sources-Linux\go.mod" (
        pushd "%ROOT%"
        go work edit -dropuse="GUI Sources-Linux" >nul 2>nul
        popd
    )
)

echo.
echo  RLdev2026-Go Build Script
echo  Target : %GOOS%/%GOARCH%
echo  Output : %OUTDIR%
for /f "delims=" %%i in ('go env GOVERSION') do echo  Go     : %%i
echo.

if /I "%GOOS%"=="windows" if /I "%GOARCH%"=="amd64" (
    echo [prep] Embedding Windows version resources...
    pushd "%ROOT%"
    go run .\kprl\internal\winresgen -root "%ROOT%"
    if errorlevel 1 (
        popd
        goto :error
    )
    popd
) else if /I "%GOOS%"=="windows" (
    echo [prep] Windows resources are currently generated for amd64 only; continuing without them for %GOARCH%.
)

set "FAILED_TOOLS="

call :build 1 kprl16 ".\kprl\cmd\kprl"
call :build 2 rlc2026 ".\rlc\cmd\rlc"
call :build_standalone 3 rlxml rlxml ".\cmd\rlxml"
call :build_standalone 4 vaconv vaconv ".\cmd\vaconv"
call :build 5 rlsave ".\kprl\cmd\rlsave"
if /I "%GOOS%"=="windows" if exist "%ROOT%\kprl\cmd\reallive-debug-launcher" (
    call :build_debug 6 reallive-debug-launcher-v2 ".\kprl\cmd\reallive-debug-launcher"
) else if /I "%GOOS%"=="windows" (
    echo [6/6] Skipping reallive-debug-launcher-v2; source directory not present.
) else (
    echo [6/6] Skipping reallive-debug-launcher-v2; Windows-only helper.
)

echo.
if "%FAILED_TOOLS%"=="" (
    echo  All tools built successfully in: %OUTDIR%
) else (
    echo  Built in: %OUTDIR%  ^(FAILED:%FAILED_TOOLS% ^)
    set "BUILD_STATUS=1"
)
echo.
dir "%OUTDIR%\*%EXT%"
echo.
goto :end

:build
echo [%~1/6] Building %~2%EXT%...
pushd "%ROOT%"
go build -trimpath -o "%OUTDIR%\%~2%EXT%" %~3
set "ERR=%ERRORLEVEL%"
popd
if not "%ERR%"=="0" (
    echo       FAILED
    set "FAILED_TOOLS=%FAILED_TOOLS% %~2"
    exit /b 0
)
echo       OK
exit /b 0

REM Builds a tool that lives in its own standalone Go module (rlxml, vaconv).
REM GOWORK=off and running from inside the module's own directory keeps its
REM dependency resolution isolated from the kprl/rlc workspace.
:build_standalone
echo [%~1/6] Building %~2%EXT% (standalone module)...
pushd "%ROOT%\%~3"
set "OLD_GOWORK=%GOWORK%"
set "GOWORK=off"
go build -trimpath -o "%OUTDIR%\%~2%EXT%" %~4
set "ERR=%ERRORLEVEL%"
set "GOWORK=%OLD_GOWORK%"
popd
if not "%ERR%"=="0" (
    echo       FAILED
    set "FAILED_TOOLS=%FAILED_TOOLS% %~2"
    exit /b 0
)
echo       OK
exit /b 0

:build_debug
echo [%~1/6] Building %~2.exe for windows/386...
pushd "%ROOT%"
set "OLD_GOOS=%GOOS%"
set "OLD_GOARCH=%GOARCH%"
set "GOOS=windows"
set "GOARCH=386"
go build -trimpath -o "%OUTDIR%\%~2.exe" %~3
set "ERR=%ERRORLEVEL%"
set "GOOS=%OLD_GOOS%"
set "GOARCH=%OLD_GOARCH%"
popd
if not "%ERR%"=="0" (
    echo       FAILED
    set "FAILED_TOOLS=%FAILED_TOOLS% %~2"
    exit /b 0
)
echo       OK
exit /b 0

:error
set "BUILD_STATUS=1"
echo.
echo  Build FAILED.
echo.

:end
exit /b %BUILD_STATUS%
