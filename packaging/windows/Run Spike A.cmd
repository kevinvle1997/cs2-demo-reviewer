@echo off
rem Runs the frame-time check: the CsMango window opens, plays the test scene
rem for about 30 seconds and closes itself. Leave the window visible and in
rem front while it runs.
setlocal
set "REPORT=%LOCALAPPDATA%\CsMango\spike-a-report.txt"
if exist "%REPORT%" del "%REPORT%"
echo Running the frame-time check. The window closes by itself in about 30 seconds.
start "" /wait "%~dp0csmango.exe" --spike-a
if not exist "%REPORT%" (
  echo.
  echo No report was written. Was the window closed early?
  pause
  exit /b 1
)
echo.
type "%REPORT%"
clip < "%REPORT%"
echo.
echo The report is on the clipboard. Paste it into the project chat.
echo It is also saved at %REPORT%
pause
