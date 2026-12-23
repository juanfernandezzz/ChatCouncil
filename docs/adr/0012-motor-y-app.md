# ADR-0012 · Motor y app
Fecha: 2026-12-22 · Estado: aceptada · Decide: Juan (D100 a D102); el cómo, Claude
## Contexto
La app hace dos cosas: manejar las páginas de las IA y llevar una ronda de investigación. Juan quiere construir otras apps sobre lo primero, empezando por una en Unity para Windows y Android. Hasta hoy, la coordinación de varios paneles vivía dentro de la interfaz.
## Decisión
1. El motor es ChatCOG: crates/chatcog y crates/chatcog-verified. Si cualquier app lo necesitaría igual, va al motor; si solo una lo usa, va a esa app.
2. El motor no conoce ninguna interfaz. Recibe la ventana por raw-window-handle, y su trabajo avanza desde el bucle de la app: con el ejecutor de su interfaz o con una llamada a Tasks::tick por cuadro.
3. El motor exige el «Sí». No tiene ninguna función que envíe de una vez: prepare_send dice dónde se enviaría, y solo PendingSend::confirmed_by_person envía, una vez. Soltarlo no envía nada. En una página real no expone scripts, DevTools, clics ni teclas.
4. Un mensaje va a un chat vacío (Chat::New) o al chat en curso (Chat::Ongoing). En curso, no se envía si el chat cambió desde que se pegó.
5. El motor devuelve errores con código y datos; cada app escribe sus textos.
6. Al cerrar el último panel y llamar a shutdown, el motor no deja nada vivo: ni ventanas, ni ganchos, ni hilos. Así puede vivir en una DLL que se descarga.
7. Windows usa wry y WebView2. Android usará WebView directamente, porque wry no crea ventanas hijas ahí. Lo que no toca una página compila en todas las plataformas.
8. Lo demostrado con Verus va en un crate aparte, que compila con cargo normal.
## Consecuencias
- El motor no ve quién pulsó: una app que contestara «Sí» sola rompería la regla sin que el motor lo note. Cada app lleva una prueba que lo vigila.
- Una app por turnos confirma cada turno; un «Sí» cubre a todos los participantes de ese turno.
- Un cambio en el motor puede pedir una versión nueva antes de usarlo en la app.
- El script de página deja de ser idéntico al de la Unity: lo mantiene el motor.
## Qué la revisaría
Que una app necesite algo del motor que la obligue a conocer otra app, o que el motor necesite saber qué interfaz lo usa.
