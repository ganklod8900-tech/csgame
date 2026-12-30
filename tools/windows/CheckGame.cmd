@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0"
set "STATUS=1"
pushd "%ROOT%" || exit /b 1
if not exist "breakwater.exe" goto missing
if not exist "asset-compiler.exe" goto missing
if not exist "assets\catalog.json" goto missing
set "BREAKWATER_ASSETS=%ROOT%assets"
set "OUTPUT=user\checks\run-%RANDOM%-%RANDOM%"
mkdir "%OUTPUT%" || goto unwritable
echo Checking installed assets...
".\asset-compiler.exe" --check >"%OUTPUT%\assets.txt" 2>&1
if not "%ERRORLEVEL%"=="0" goto bad
pushd "%OUTPUT%" || goto bad
echo Running the Caldera range at 1280x720...
start "" /b /wait "%ROOT%breakwater.exe" --map caldera --test-play --preset Low --no-cull --frames 53 --size 1280x720 --capture caldera.png --benchmark report.json >"client.txt" 2>&1
set "GAME_EXIT=%ERRORLEVEL%"
popd
if not "%GAME_EXIT%"=="0" goto bad
if not exist "%OUTPUT%\caldera.png" goto bad
if not exist "%OUTPUT%\report.json" goto bad
pushd "%OUTPUT%" || goto bad
echo Running the Fjell range at 1280x720...
start "" /b /wait "%ROOT%breakwater.exe" --map fjell --test-play --preset Low --no-cull --frames 16 --size 1280x720 --capture fjell.png --benchmark fjell.json >"fjell.txt" 2>&1
set "GAME_EXIT=%ERRORLEVEL%"
popd
if not "%GAME_EXIT%"=="0" goto bad
if not exist "%OUTPUT%\fjell.png" goto bad
if not exist "%OUTPUT%\fjell.json" goto bad
echo PASS. Both maps, training shots and screenshots completed.
echo A short run checks startup only. It is not a performance benchmark.
set "STATUS=0"
goto result

:bad
echo Check failed. Look at the files in the diagnostics folder.
:result
echo Output folder: "%ROOT%%OUTPUT%"
goto finish

:missing
echo Put CheckGame.cmd next to breakwater.exe in the extracted game folder.
goto finish

:unwritable
echo Extract the complete game to a writable folder and try again.

:finish
popd
if /i not "%~1"=="--no-pause" pause
exit /b %STATUS%
