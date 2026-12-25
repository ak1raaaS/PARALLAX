@echo off
setlocal
if exist "config.ini" goto ready
echo Конфигурация не найдена
goto finish
:ready
call :welcome
goto finish
:welcome
echo Проект открыт
exit /b
:finish
endlocal
