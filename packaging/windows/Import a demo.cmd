@echo off
rem Drag one or more .dem files onto this file. Each one is stored in the
rem library with its tables, read back, and reported with its timings.
setlocal
if "%~1"=="" (
  echo Drag one or more .dem files onto this file.
  pause
  exit /b 1
)
"%~dp0csmango_worker.exe" import %*
echo.
pause
