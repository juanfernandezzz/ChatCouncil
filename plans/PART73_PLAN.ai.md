@PlannablePlan v0.1

ID=PART-073
PH=División · etapa 3 · medición
SCN=SCN-073
OUT=Se sabe, con números de la misma sesión, si la app sobre ChatCOG publicado es igual o más rápida que antes de la división, y si la pausa nueva baja el tiempo de pegado.
DEP=[PART-072]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- El rendimiento va primero: ninguna pérdida pasa sin verse.

CTX:
- PART-068 midió +16,5 ms de mediana en un pegado de 30.000 caracteres después del corte. PART-070 cambió la pausa entre consultas para recuperarlos, y eso no se ha medido en la app.
- Tres lados: A, el ejecutable de C:\cc-target\b65 (antes del corte); B, el de después que guarda C:\cc-target\b68 (con la pausa fija de 100 ms); C, el artefacto ResearchCouncil-exe del PR de PART-072.

C:
- El arnés es el de C:\cc-target\b68, copiado a C:\cc-target\b73. Solo cambian el nombre del ejecutable, el de la ventana y las rutas. Mismas páginas, mismo texto y mismo perfil de prueba que en PART-068.
- Solo se mide. Ningún código cambia en esta parte.

F:
- C:\cc-target\b73
- bench/resultados/division-73.json; plans/PART73_PLAN.ai.md; MASTER_PLAN.md; PLAN_STATE.md; PLAN_EVIDENCE.md; handoff.md

T:
- arnés; pegado intercalado; arranque, CPU y memoria intercalados; resultado.

AC:
1. Pegado de 30.000 caracteres: nueve corridas por lado, intercaladas ABC, con la CPU en reposo anotada. Mediana, dispersión y diferencia de C contra A y contra B, con su valor p por permutación.
2. Arranque, CPU en reposo y memoria: tres corridas por lado, intercaladas ABC, con la cantidad de procesos de cada una. En PART-068, una de tres corridas tuvo 17 procesos y unos 200 MiB más: dices si vuelve a pasar y en qué lado.
3. division-73.json con conteos y tiempos, sin texto de respuestas.
4. La conclusión, con esta regla fijada antes de medir: la pausa nueva se queda si la mediana de C es menor que la de B. Si no lo es, lo dices, y volver a 100 ms va en otro lote de chatcog.

V:
- La tabla de las tres medidas por lado y el JSON.

DONE:
- AC 1 a 4 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si la dispersión de un lado pasa de 10 %, repites la serie completa una vez y entregas las dos.
- S2: si el arnés no corre con el ejecutable nuevo sin cambiar algo más que nombres y rutas, paras esa medida y dices qué falta.
