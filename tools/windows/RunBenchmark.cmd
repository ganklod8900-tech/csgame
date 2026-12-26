@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0"
set "ERRORLEVEL="
set "RANDOM="
set "SIZE="
set "PRESET="
set "VENUE="
pushd "%ROOT%" || exit /b 1
if not exist "breakwater.exe" goto missing
if not exist "assets\catalog.json" goto missing
echo BREAKWATER  /  FRAME LAB
echo 12 warm-up frames and 1440 measured frames. Close other games before starting.
echo.
choice /c 12Q /n /m "Map [1] Caldera 07  [2] Fjell 12  [Q] Quit: "
if errorlevel 3 goto quit
if not errorlevel 1 goto quit
if "%ERRORLEVEL%"=="1" set "VENUE=caldera"
if "%ERRORLEVEL%"=="2" set "VENUE=fjell"
if not defined VENUE goto failed
echo.
echo Select an explicit render size. Choose one that fits your display.
echo [1] 1280x720  [2] 1600x900  [3] 1920x1080  [4] 2560x1440  [5] 3440x1440  [6] 3840x2160
choice /c 123456Q /n /m "Resolution [1-6], Q to quit: "
if errorlevel 7 goto quit
if not errorlevel 1 goto quit
set "SELECTION=%ERRORLEVEL%"
if "%SELECTION%"=="1" set "SIZE=1280x720"
if "%SELECTION%"=="2" set "SIZE=1600x900"
if "%SELECTION%"=="3" set "SIZE=1920x1080"
if "%SELECTION%"=="4" set "SIZE=2560x1440"
if "%SELECTION%"=="5" set "SIZE=3440x1440"
if "%SELECTION%"=="6" set "SIZE=3840x2160"
if not defined SIZE goto failed
echo.
echo [1] Competitive  [2] Low  [3] Medium  [4] High  [5] Ultra
choice /c 12345Q /n /m "Preset [1-5], Q to quit: "
if errorlevel 6 goto quit
if not errorlevel 1 goto quit
set "SELECTION=%ERRORLEVEL%"
if "%SELECTION%"=="1" set "PRESET=Competitive"
if "%SELECTION%"=="2" set "PRESET=Low"
if "%SELECTION%"=="3" set "PRESET=Medium"
if "%SELECTION%"=="4" set "PRESET=High"
if "%SELECTION%"=="5" set "PRESET=Ultra"
if not defined PRESET goto failed
echo.
choice /c 123Q /n /m "Backend [1] Auto  [2] Vulkan  [3] DX12  [Q] Quit: "
if errorlevel 4 goto quit
if not errorlevel 1 goto quit
set "SELECTION=%ERRORLEVEL%"
if "%SELECTION%"=="1" set "WGPU_BACKEND="
if "%SELECTION%"=="2" set "WGPU_BACKEND=vulkan"
if "%SELECTION%"=="3" set "WGPU_BACKEND=dx12"
set "BREAKWATER_ASSETS=%ROOT%assets"
set "FOLDER=user\bench\%VENUE%-%PRESET%-%SIZE%-%RANDOM%-%RANDOM%"
mkdir "%FOLDER%" || goto failed
pushd "%FOLDER%" || goto failed
echo Running %VENUE% at %SIZE% / %PRESET%...
ver >system.txt
if defined PROCESSOR_IDENTIFIER set PROCESSOR_IDENTIFIER>>system.txt
reg query "HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0" /v ProcessorNameString >>system.txt 2>nul
echo Requested %VENUE% / %SIZE% / %PRESET% >>system.txt
start "" /b /wait "%ROOT%breakwater.exe" --map %VENUE% --tour 0 --clean --frames 1452 --warmup 12 --size %SIZE% --preset %PRESET% --benchmark timing.json >client.txt 2>&1
set "STATUS=%ERRORLEVEL%"
popd
if not "%STATUS%"=="0" goto failed
if not exist "%FOLDER%\timing.json" goto failed
echo.
echo Load timing.json in FrameLab.html. Check the recorded size before comparing runs.
echo "%ROOT%%FOLDER%\timing.json"
pause
goto quit

:missing
echo Place this script next to breakwater.exe in the extracted game folder.
goto error

:failed
echo Benchmark failed. Check available disk space, display size and graphics drivers.
echo If available, inspect "%ROOT%%FOLDER%\client.txt".

:error
popd
pause
exit /b 1

:quit
popd
exit /b 0
