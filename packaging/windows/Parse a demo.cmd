@echo off
rem Drag one or more .dem files onto this file. Each one is read by the
rem worker, which prints its map, game build, rounds, players and timings.
setlocal
if "%~1"=="" (
  echo Drag one or more .dem files onto this file.
  pause
  exit /b 1
)
"%~dp0csmango_worker.exe" parse %*
echo.
pause
