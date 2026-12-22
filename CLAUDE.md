@AGENTS.md

## Agent skills

### Issue tracker

Los issues viven en GitHub Issues de juanfernandezzz/ChatCouncil. See `docs/agents/issue-tracker.md`.

### Triage labels

Las cinco etiquetas canónicas por defecto. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: un `CONTEXT.md` y `docs/adr/`. See `docs/agents/domain.md`.

## CI y verificación (D97)

- Después de cada `git push` esperas la corrida del CI de ese commit con `gh run watch <id> --exit-status`, con su salida descartada, y no sigues con otra tarea hasta que termine. El hook `scripts/hooks/tras-push.ps1` lo hace solo.
- Si la corrida falla, lees solo el resumen que deja el hook (las anotaciones o las primeras líneas del error, nunca el log completo), arreglas la causa y vuelves a subir.
- El trabajo `verus` corre antes que todo; si falla, no se compila nada.
- Al cerrar una tarea, el hook `scripts/hooks/al-cerrar.ps1` revisa que la última corrida de tu rama esté en verde.
- Si el mismo error vuelve tres veces seguidas, paras y reportas en Serie E.
