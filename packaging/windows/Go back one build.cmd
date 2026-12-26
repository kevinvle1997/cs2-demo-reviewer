@echo off
rem Puts back the CsMango build that the last update replaced. Run it again
rem to return to the newer one. Your library, settings and clips stay where
rem they are.
rem The swap replaces this file too, and cmd reads a batch file line by line
rem as it goes, so everything after this comment is one line, read whole
rem before the swap starts.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Update CsMango.ps1" -Back %* & echo. & pause & exit /b
