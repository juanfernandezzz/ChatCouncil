//! La ventana de la app (PART-014): la misma estructura y los mismos textos que Ronda.uxml y
//! Configuracion.uxml, con los controles de Slint. Los textos que vienen de nucleo::ajustes los pone
//! interfaz.rs; acá quedan los literales del uxml.

/// D27, A3: el alto mínimo de la página del proveedor; el asa del campo no lo achica más.
pub const ALTO_MINIMO_PANEL: f32 = 200.0;

slint::slint! {
    import { Button, CheckBox, ComboBox, LineEdit, ScrollView, TextEdit, AboutSlint, Palette } from "std-widgets.slint";

    // ADR-0010, punto 11 (enmienda D38.2): la ventana dice «ChatCouncil».
    // ARR-007: con -autoprueba no se arma la interfaz; el panel va en una ventana sola.
    export component Lienzo inherits Window {
        title: "ChatCouncil";
        width: 800px;
        height: 600px;
    }

    export struct Plaza { indice: int }
    export struct Cuenta { id: string, nombre: string, estado: string }
    export struct Fila { id: string, nombre: string, estado: string, icono: string, rol: bool, visible: bool, actual: bool }
    export struct Anterior { id: string, pregunta: string, detalle: string, carpeta: string }
// D6, D7: un renglón del menú. El grupo va solo en el primero de cada grupo; el motivo, si está deshabilitado.
export struct Renglon { grupo: string, texto: string, motivo: string }
// PART-037 (C2): una casilla del diálogo de las partes del informe; la fija va marcada y no se cambia.
export struct CasillaDialogo { texto: string, marcada: bool, fija: bool }

    // A1 (D28): con un menú, un diálogo o el cajón abiertos, el fondo queda inerte (Slint 1.18 no saca nodos
    // del árbol de accesibilidad). Si el foco cae en el fondo (Tab), escapes sube y el modal lo recupera.
    global Modal {
        in-out property <bool> abierto;
        in-out property <int> escapes;
    }

    // C (PART-018): colores que siguen al tema. El rojo de los problemas (#C42B1C) da 3,0:1 sobre el fondo
    // oscuro; #FF99A4 da 8,4:1 (WCAG 1.4.3). Los bordes de controles y el asa con Palette.border dan 1,25:1 en
    // oscuro; el primer plano al 50 % da 5,2:1 (WCAG 1.4.11) y en claro queda igual que Palette.border.
    global Tono {
        out property <color> problema: Palette.color-scheme == ColorScheme.dark ? #FF99A4 : #C42B1C;
        out property <brush> trazo: Palette.foreground.transparentize(50%);
    }

    // PART-044 (C4): el énfasis de la app. El texto encima da 16,7:1 (WCAG 1.4.3).
    global Enfasis {
        out property <color> fondo: #00FFFF;
        out property <color> texto: #000000;
        // PART-046: en tema claro el cian da 1,25:1 contra el fondo; el borde lo delimita a 3:1 o más (WCAG 1.4.11).
        out property <length> borde: Palette.color-scheme == ColorScheme.light ? 1px : 0px;
        out property <color> color-borde: #006B6B;
    }

    // El foco visible de todos los controles: un borde de 2 px en #3A79E0 (WCAG 2.4.7).
    component Anillo inherits Rectangle {
        in property <bool> foco;
        border-width: foco ? 2px : 0px;
        border-color: #3A79E0;
        border-radius: 6px;
    }

    // Botón con 48 dp de alto mínimo (WCAG 2.5.8) y el foco en #3A79E0.
    component Boton inherits Rectangle {
        in property <string> text;
        in property <bool> primario;
        in property <bool> habilitado: true;
        // Un botón que despliega o pliega algo: el lector oye el estado.
        in property <bool> expandible;
        in property <bool> expandido;
        // El nombre para el lector cuando el texto es un signo (‹ ›).
        in property <string> etiqueta;
        // Los botones del menú, el diálogo y el cajón; los demás quedan inertes con un modal abierto.
        in property <bool> en-modal;
        property <bool> inerte: Modal.abierto && !root.en-modal;
        property <bool> enfocado: b.has-focus;
        changed enfocado => { if (self.enfocado && self.inerte) { Modal.escapes += 1; } }
        callback clicked;
        min-height: 48px;
        min-width: max(48px, b.min-width);
        preferred-width: b.preferred-width;
        horizontal-stretch: 0;
        forward-focus: b;
        b := Button {
            width: parent.width;
            height: parent.height;
            text: root.text;
            primary: root.primario;
            enabled: root.habilitado;
            accessible-label: root.etiqueta != "" ? root.etiqueta : root.text;
            accessible-enabled: root.habilitado && !root.inerte;
            accessible-expandable: root.expandible;
            accessible-expanded: root.expandido;
            clicked => { if (!root.inerte) { root.clicked(); } }
        }
        // PART-044 (C4): Slint tiñe su énfasis con el color de Windows y Palette no deja fijarlo: el primario se
        // pinta encima, sin eventos ni nombre propio; el botón de abajo sigue siendo el que se pulsa y se lee.
        if root.primario && root.habilitado : Rectangle {
            border-radius: 4px;
            border-width: Enfasis.borde;
            border-color: Enfasis.color-borde;
            background: b.pressed ? Enfasis.fondo.with-alpha(0.8) : Enfasis.fondo;
            Text { text: root.text; color: Enfasis.texto; horizontal-alignment: center; vertical-alignment: center; accessible-role: none; }
        }
        Anillo { foco: b.has-focus; }
    }

    component Marcar inherits Rectangle {
        in property <string> text;
        in-out property <bool> checked;
        in property <bool> en-modal;
        in property <bool> fija;
        callback cambio(bool);
        property <bool> inerte: Modal.abierto && !root.en-modal;
        property <bool> enfocado: c.has-focus;
        changed enfocado => { if (self.enfocado && self.inerte) { Modal.escapes += 1; } }
        min-height: 48px;
        preferred-width: c.preferred-width;
        horizontal-stretch: 0;
        c := CheckBox {
            width: parent.width;
            height: parent.height;
            text: root.text;
            enabled: !root.inerte && !root.fija;
            checked <=> root.checked;
            toggled => { root.cambio(self.checked); }
        }
        // PART-044 (C4): la casilla marcada, con el énfasis de la app, sobre la caja de 18 px de CheckBox.
        if root.checked && !root.inerte && !root.fija : Rectangle {
            x: 0px;
            y: (parent.height - self.height) / 2;
            width: 18px;
            height: 18px;
            border-radius: 2px;
            background: Enfasis.fondo;
            Path {
                width: 100%; height: 100%; viewbox-width: 18; viewbox-height: 18;
                stroke: Enfasis.texto; stroke-width: 2px;
                commands: "M 4 9 L 7.5 12.5 L 14 5.5";
            }
        }
        Anillo { foco: c.has-focus; }
    }

    component Elegir inherits VerticalLayout {
        in property <string> etiqueta;
        in property <[string]> opciones;
        in-out property <int> indice;
        property <bool> enfocado: cb.has-focus;
        changed enfocado => { if (self.enfocado && Modal.abierto) { Modal.escapes += 1; } }
        forward-focus: cb;
        spacing: 4px;
        Text { text: root.etiqueta; wrap: word-wrap; color: Palette.foreground; }
        Rectangle {
            min-height: 48px;
            cb := ComboBox {
                width: parent.width;
                height: parent.height;
                model: root.opciones;
                current-index <=> root.indice;
                enabled: !Modal.abierto;
                accessible-label: root.etiqueta;
            }
            Anillo { foco: cb.has-focus; }
        }
    }

    component Parrafo inherits Text {
        wrap: word-wrap;
        color: Palette.foreground;
    }

    component Secundario inherits Text {
        wrap: word-wrap;
        color: Palette.foreground.transparentize(35%);
    }

    component TituloBloque inherits Text {
        font-weight: 600;
        font-size: 1.15rem;
        wrap: word-wrap;
        color: Palette.foreground;
    }

    // IFZ-023 (IconoEstado.cs): una forma por estado, así se distingue sin color (WCAG 1.4.1). Va siempre
    // junto a la palabra del estado, que es lo que lee el lector.
    component Icono inherits Rectangle {
        in property <string> estado;
        property <brush> tinta: Palette.foreground;
        property <brush> fondo: Palette.background;
        width: 16px;
        height: 16px;
        if root.estado != "problema" && root.estado != "" : Rectangle {
            width: 14px;
            height: 14px;
            border-radius: 7px;
            border-width: 2px;
            border-color: root.tinta;
            background: root.estado == "capturado" ? root.tinta : transparent;
        }
        // PART-059 (T1): «pegado» es el círculo con un punto.
        if root.estado == "pegado" : Rectangle { width: 5px; height: 5px; border-radius: 2.5px; background: root.tinta; }
        if root.estado == "capturado" : Path {
            width: 16px; height: 16px; viewbox-width: 16; viewbox-height: 16;
            stroke: root.fondo; stroke-width: 2px;
            commands: "M 4.8 8 L 7.3 10.5 L 11.2 5.5";
        }
        if root.estado == "problema" : Path {
            width: 16px; height: 16px; viewbox-width: 16; viewbox-height: 16;
            fill: root.tinta;
            commands: "M 8 1 L 15 15 L 1 15 Z";
        }
        if root.estado == "problema" : Path {
            width: 16px; height: 16px; viewbox-width: 16; viewbox-height: 16;
            stroke: root.fondo; stroke-width: 2px;
            commands: "M 8 6 L 8 10.5 M 8 12 L 8 13.5";
        }
    }

    // ESC-005 e IFZ-012: «Tu pregunta» con un asa debajo para fijar su alto arrastrando (Aplicacion.Asa).
    component CampoPregunta inherits VerticalLayout {
        in-out property <string> texto;
        in-out property <length> alto;
        // D27, A3: el tope del asa en la ventana actual.
        in property <length> maximo: 600px;
        property <length> alto-al-tomar;
        property <length> y-al-tomar;
        // IFZ-011: Deshacer es de un nivel, como en el menú de Windows: usarlo otra vez rehace.
        property <string> previo;
        property <string> anterior;
        property <bool> hay-anterior;
        init => { root.previo = root.texto; }
        changed texto => { root.anterior = root.previo; root.previo = root.texto; root.hay-anterior = true; }
        // IFZ-011: el menú de edición de Windows. Recibe la selección y dónde abrirlo (x negativo: junto al
        // puntero), y devuelve el ítem elegido (0 si ninguno).
        callback menu-contextual(int, int, bool, length, length) -> int;
        // Dónde está el cursor del texto, para abrir el menú con el teclado junto a él.
        property <Point> cursor;
        function menu-de-edicion(x: length, y: length) {
            campo.focus();
            let a = min(campo.anchor-position-byte-offset, campo.cursor-position-byte-offset);
            let b = max(campo.anchor-position-byte-offset, campo.cursor-position-byte-offset);
            let elegido = root.menu-contextual(a, b, root.hay-anterior, x, y);
            if (elegido == 1) { root.texto = root.anterior; }
            if (elegido == 2) { campo.cut(); }
            if (elegido == 3) { campo.copy(); }
            if (elegido == 4) { campo.paste(); }
            // 5, Eliminar: la interfaz ya sacó la selección del texto.
            if (elegido == 5) { campo.set-selection-offsets(a, a); }
            if (elegido == 6) { campo.select-all(); }
            campo.focus();
        }
        property <bool> enfocado: campo.has-focus;
        changed enfocado => { if (self.enfocado && Modal.abierto) { Modal.escapes += 1; } }
        spacing: 2px;
        Text { text: "Tu pregunta"; color: Palette.foreground; accessible-role: none; }
        Rectangle {
            height: root.alto;
            border-width: 1px;
            border-color: Tono.trazo;
            border-radius: 4px;
            background: Palette.alternate-background;
            // TextEdit trae su propio menú (en inglés, sin Deshacer ni Eliminar): el campo es un TextInput y el
            // clic derecho, que TextInput deja pasar, llega a este TouchArea. A2: Mayús+F10 y la tecla de menú
            // abren el mismo menú junto al cursor; el FocusScope no se enfoca ni con clic ni con Tab: ve las teclas del campo.
            FocusScope {
                focus-on-click: false;
                focus-on-tab-navigation: false;
                capture-key-pressed(e) => {
                    if ((e.text == Key.F10 && e.modifiers.shift) || e.text == Key.Menu) {
                        root.menu-de-edicion(campo.absolute-position.x + root.cursor.x, campo.absolute-position.y + root.cursor.y + 20px);
                        return accept;
                    }
                    reject
                }
            TouchArea {
                pointer-event(e) => {
                    if (e.button == PointerEventButton.right && e.kind == PointerEventKind.up) {
                        root.menu-de-edicion(-1px, -1px);
                    }
                }
                vista := ScrollView {
                    x: 6px;
                    y: 4px;
                    width: parent.width - 12px;
                    height: parent.height - 8px;
                    content-width: self.visible-width;
                    content-height: max(self.visible-height, campo.preferred-height);
                    campo := TextInput {
                        width: vista.visible-width;
                        text <=> root.texto;
                        single-line: false;
                        wrap: word-wrap;
                        color: Palette.foreground;
                        selection-background-color: Enfasis.fondo;
                        selection-foreground-color: Enfasis.texto;
                        read-only: Modal.abierto;
                        accessible-label: "Tu pregunta";
                        // El cursor no se va de la vista al escribir (como TextEdit).
                        cursor-position-changed(c) => {
                            root.cursor = c;
                            if (c.y + vista.content-y < 0px) {
                                vista.content-y = -c.y;
                            } else if (c.y + vista.content-y > vista.visible-height - 20px) {
                                vista.content-y = min(0px, vista.visible-height - c.y - 20px);
                            }
                        }
                    }
                }
            }
            }
            Anillo { foco: campo.has-focus; }
        }
        Rectangle {
            height: 12px;
            Rectangle { width: 32px; height: 4px; border-radius: 2px; background: Tono.trazo; }
            ta := TouchArea {
                mouse-cursor: ns-resize;
                pointer-event(e) => {
                    if (e.kind == PointerEventKind.down) {
                        root.alto-al-tomar = root.alto;
                        root.y-al-tomar = self.absolute-position.y + self.mouse-y;
                    }
                }
                moved => {
                    if (self.pressed) {
                        root.alto = clamp(root.alto-al-tomar + self.absolute-position.y + self.mouse-y - root.y-al-tomar, 48px, max(48px, root.maximo));
                    }
                }
            }
        }
        // Sin texto de ayuda al pasar el puntero: el cursor ns-resize y la marca ya dicen que se arrastra, y un
        // elemento cuyo tamaño dependa del puntero mueve todo lo de abajo (y el panel nativo) con solo pasar el mouse.
    }

    // Una fila de la lista de paneles: enfocable y con Enter, como un botón (WCAG 2.1.1).
    component FilaPanel inherits Rectangle {
        in property <Fila> fila;
        // El origen («clic», «Enter», «Espacio», «lector») solo lo usa el diagnóstico (PART-040).
        callback activar(string);
        // PART-059 (AC5): con el botón izquierdo apretado, más de 6 px arrastra la fila; al soltarla se mueve tantas
        // filas como se corrió. Un clic corto sigue seleccionando: «arrastro» se borra al apretar, no al soltar,
        // porque la TouchArea llama a clicked antes que al pointer-event de soltar.
        callback mover(int);
        property <bool> arrastrando;
        property <bool> arrastro;
        min-height: 48px;
        background: root.arrastrando ? Enfasis.fondo.transparentize(85%) : fila.actual ? Enfasis.fondo.transparentize(70%) : transparent;
        // PART-047: en oscuro el cian al 30 % da 2,33:1 contra el fondo; el borde #00FFFF la delimita (WCAG 1.4.11).
        border-width: fila.actual ? 1px : 0px;
        border-color: Palette.color-scheme == ColorScheme.dark ? Enfasis.fondo : Enfasis.color-borde;
        border-radius: 6px;
        // IFZ-020 y 021: la fila es un botón para el lector, con el proveedor y el estado unidos con «, ».
        accessible-role: button;
        accessible-label: fila.nombre + ", " + fila.estado;
        accessible-enabled: !Modal.abierto;
        accessible-action-default => { if (!Modal.abierto) { root.activar("lector"); } }
        property <bool> enfocado: fs.has-focus;
        changed enfocado => { if (self.enfocado && Modal.abierto) { Modal.escapes += 1; } }
        ta := TouchArea {
            mouse-cursor: root.arrastrando ? MouseCursor.grabbing : MouseCursor.default;
            pointer-event(e) => {
                if (e.kind == PointerEventKind.down) { root.arrastro = false; }
                if (e.kind == PointerEventKind.up && root.arrastrando) {
                    root.arrastrando = false;
                    root.mover(round((self.mouse-y - self.pressed-y) / root.height));
                }
                if (e.kind == PointerEventKind.cancel) { root.arrastrando = false; }
            }
            moved => {
                if (self.pressed && !root.arrastrando && !Modal.abierto && abs(self.mouse-y - self.pressed-y) > 6px) {
                    root.arrastrando = true;
                    root.arrastro = true;
                }
            }
            clicked => { if (!root.arrastro) { fs.focus(); root.activar("clic"); } }
        }
        // PART-040: sin esto el FocusScope, que va encima, se queda con la presión del primer clic y la TouchArea
        // de abajo nunca recibe el `clicked` (diagnóstico: clic-fila no llegaba; el segundo clic, con foco, sí).
        fs := FocusScope {
            focus-on-click: false;
            key-pressed(e) => {
                if (!Modal.abierto && (e.text == Key.Return || e.text == " ")) { root.activar(e.text == " " ? "Espacio" : "Enter"); return accept; }
                reject
            }
        }
        HorizontalLayout {
            padding-left: 12px;
            padding-right: 12px;
            spacing: 8px;
            VerticalLayout { alignment: center; Icono { estado: fila.icono; } }
            // INV-IFZ-005: los textos de la fila no son nodos propios del lector; los dice la fila.
            // Nombre sobre estado: juntos se leen como una sola cosa y la columna no necesita más de lo que miden.
            VerticalLayout {
                alignment: center;
                horizontal-stretch: 1;
                Text { text: fila.nombre; font-weight: 600; overflow: elide; color: Palette.foreground; accessible-role: none; }
                Text { text: fila.estado; font-size: 0.85rem; overflow: elide; color: Palette.foreground.transparentize(35%); accessible-role: none; }
            }
        }
        Anillo { foco: fs.has-focus; }
    }

    export component Ventana inherits Window {
        title: "ChatCouncil";
        icon: @image-url("../../../marca/windows/chatcouncil-256.png");
        // main.rs abrir_maximizada usa este tamaño: si cambia, cambia allá también.
        preferred-width: 1280px;
        preferred-height: 800px;
        min-width: 360px;
        min-height: 480px;

        // ----- clases de ancho (D3), secciones (D2) y primer arranque (ARR-002)
        in property <bool> primer-arranque;
        in-out property <string> seccion: "ronda";
        // El ancho se copia con changed: atado directo a width, el riel cambia el mínimo de la ventana y forma un ciclo.
        property <length> ancho-visto: 1280px;
        init => { self.ancho-visto = self.width; }
        changed width => { self.ancho-visto = self.width; }
        out property <bool> ancha: root.ancho-visto >= 840px;
        // PART-039 (E): dónde empieza la página y dónde la lista; la prueba de la interfaz las compara.
        out property <length> pagina-y: pagina.absolute-position.y;
        out property <length> lista-y: lista.absolute-position.y;
        // PART-059 (AC5): dónde empieza la primera fila de los investigadores; la prueba de la interfaz arrastra ahí.
        out property <length> filas-x: filas-inv.absolute-position.x;
        out property <length> filas-y: filas-inv.absolute-position.y;
        out property <bool> compacta: root.ancho-visto < 600px;
        out property <bool> riel-visible: !root.primer-arranque && !root.compacta;
        // A4 (D28): al cambiar de clase, lo enfocado puede dejar de existir y F1 a F5 no llegarían (como en D49).
        changed ancha => { if (!Modal.abierto) { teclas.focus(); } }
        changed compacta => { if (!Modal.abierto) { teclas.focus(); } }
        in-out property <bool> cajon-abierto;
        // IFZ-013: el cajón aparta la página nativa, que va encima de todo lo que dibuja Slint.
        // Al cerrarse el cajón, el diálogo o el menú, el foco quedaba en un elemento que ya no existe y F1 a F5
        // dejaban de llegar (D49): vuelve a la ventana, salvo que se haya abierto otro, que se queda con el foco.
        changed cajon-abierto => { Modal.abierto = root.cajon-abierto || root.capa-abierta || root.menu-abierto; root.area-cambio(); root.cuenta-area-cambio(); if (!root.cajon-abierto && !root.capa-abierta && !root.menu-abierto) { teclas.focus(); } }
        callback seccion-cambiada(string);
        callback tecla(string);
        // IFZ-011: el menú de edición de Windows sobre «Tu pregunta».
        callback menu-contextual(int, int, bool, length, length) -> int;
        out property <bool> oscuro-aplicado: Palette.color-scheme == ColorScheme.dark;
        // D26: el contenido llena la ventana; la prueba de la interfaz lo mide.
        out property <length> ancho-contenido: contenido.width;
        out property <length> alto-contenido: contenido.height;

        // ----- Ronda (la mínima de PART-014; PART-015 la conecta)
        in property <[Fila]> filas;
        in property <string> titulo-investigadores;
        in property <bool> roles-visibles;
        in property <string> barra-titulo;
        in property <int> etapa-actual;
        in property <string> paso-texto;
        in property <bool> paso-habilitado;
        in property <string> frase;
        in property <string> contadores;
        in property <string> contadores-angosta;
        in property <string> resultado;
        in property <bool> resultado-problema;
        in property <string> cabecera-titulo;
        // ESC-005: la pregunta, en la guía (ancha) o abajo (angosta), solo en su etapa (D32).
        in-out property <string> pregunta;
        in property <bool> etapa-pregunta;
        // IFZ-012: el alto del campo, que fija el asa entre 48 y 600.
        in-out property <length> alto-pregunta: 96px;
        // IFZ-005 y IFZ-023: el panel a la vista.
        in property <string> icono-visible;
        in property <string> cabecera-problema;
        in property <string> selector-texto;
        in property <string> selector-problema;
        in property <string> accion-texto;
        in property <bool> ocupado;
        callback accion-panel();
        callback mover(int);
        // IFZ-024: el diálogo propio, con la página apartada mientras está abierto.
        // PART-059 (AC4): con un menú, un diálogo o el cajón abiertos, la página se esconde y en su área va su captura
        // reducida, estirada con filtro suave, bajo un velo negro de 0,55, sin animación.
        in property <bool> velo-visible;
        in property <image> velo-imagen;
        in-out property <bool> capa-abierta;
        changed capa-abierta => { Modal.abierto = root.cajon-abierto || root.capa-abierta || root.menu-abierto; root.area-cambio(); root.cuenta-area-cambio(); if (!root.cajon-abierto && !root.capa-abierta && !root.menu-abierto) { root.devolver-foco-de-la-capa(); } }
        // ESC-015: la ventana de «Enviar a todos» devuelve el foco a su botón, si sigue a la vista.
        in property <string> capa-cual;
        function devolver-foco-de-la-capa() {
            if (root.seccion == "ronda" && root.capa-cual == "enviar" && root.enviar-visible) {
                if (root.ancha) { enviar-ancha.focus(); } else { enviar-angosta.focus(); }
            } else { teclas.focus(); }
        }
        // ESC-014: «Enviar a todos», junto al paso de las etapas que envían.
        in property <bool> enviar-visible;
        callback enviar-a-todos();
        in property <string> dialogo-cancelar-texto: "Cancelar";
        in property <bool> dialogo-foco-en-cancelar;
        in property <string> dialogo-titulo;
        in property <string> dialogo-texto;
        in property <bool> dialogo-con-campo;
        in-out property <string> dialogo-campo;
        in property <string> dialogo-casilla-texto;
        // Varias casillas, con su estado en el núcleo de la interfaz; cerrar el diálogo equivale a guardar.
        in property <[CasillaDialogo]> dialogo-casillas;
        in property <bool> dialogo-guarda-al-cerrar;
        callback dialogo-casilla-cambio(int, bool);
        in-out property <bool> dialogo-casilla;
        in property <string> dialogo-aceptar-texto;
        callback dialogo-aceptar();
        callback dialogo-cancelar();
        // Esc y el fondo: cancelan, salvo en el diálogo de las partes del informe, donde guardan lo marcado.
        function cerrar-dialogo() {
            if (root.dialogo-guarda-al-cerrar) { root.dialogo-aceptar(); } else { root.dialogo-cancelar(); }
        }
        callback paso();
        // D6, D7: los menús. El origen es el botón que lo abrió, en coordenadas de la ventana.
        in property <[Renglon]> menu-items;
        in-out property <bool> menu-abierto;
        changed menu-abierto => { Modal.abierto = root.cajon-abierto || root.capa-abierta || root.menu-abierto; root.area-cambio(); root.cuenta-area-cambio(); if (!root.cajon-abierto && !root.capa-abierta && !root.menu-abierto) { root.devolver-foco-del-menu(); } }
        // A3 (D28): qué botón abrió el menú; al cerrarse, el foco vuelve a él si sigue a la vista.
        property <string> menu-cual;
        function devolver-foco-del-menu() {
            let ronda = root.seccion == "ronda";
            if (ronda && root.ancha && root.menu-cual == "panel") { mas-panel.focus(); }
            else if (ronda && root.ancha && root.menu-cual == "ronda") { ronda-menu.focus(); }
            else if (ronda && !root.ancha && root.menu-cual == "angosta") { mas-angosta.focus(); }
            else if (ronda && !root.ancha && root.menu-cual == "paneles") { ver-todos.focus(); }
            else { teclas.focus(); }
            root.menu-cual = "";
        }
        in-out property <length> menu-origen-x;
        in-out property <length> menu-origen-arriba;
        in-out property <length> menu-origen-abajo;
        callback abrir-menu(string);
        callback menu-item(int);
        in property <bool> investigadores-visibles: true;
        callback seleccionar(string);
        callback origen-fila(string);
        // PART-059 (AC5): la fila arrastrada y cuántas filas se movió (negativo, hacia arriba).
        callback mover-fila(string, int);
        out property <length> area-x: pagina.absolute-position.x;
        out property <length> area-y: pagina.absolute-position.y;
        out property <length> area-ancho: pagina.width;
        out property <length> area-alto: pagina.height;
        callback area-cambio();

        // ----- Ajustes (Configuracion.uxml); los textos de nucleo::ajustes los pone la interfaz
        in property <string> titulo-ajustes;
        in property <string> bienvenida;
        in property <int> paso-guia;
        in property <string> texto-paso-guia;
        in property <[Plaza]> plazas;
        property <int> foco-formulario;
        in property <[string]> nombres-investigador;
        in property <[string]> nombres;
        // Integrador y redactor: los mismos que verifican, los de clase operador (PART-055).
        in property <[string]> nombres-rol;
        in-out property <int> idx-integrador;
        in-out property <int> idx-verificador1;
        in-out property <int> idx-verificador2;
        in-out property <int> idx-redactor;
        // PART-056 (AC2): «Ninguno» y los operadores.
        in property <[string]> nombres-verificador3;
        in-out property <int> idx-verificador3;
        in property <[string]> etiquetas-rol;
        in property <string> aviso-reabrir;
        in property <string> mensaje;
        in property <bool> mensaje-problema;
        in property <string> texto-cuentas;
        in property <string> texto-entrar;
        in property <string> texto-ir-a-la-ronda;
        in property <[Cuenta]> cuentas;
        in property <bool> vista-cuenta;
        in property <string> cuenta-titulo;
        in property <string> cuenta-estado;
        out property <length> cuenta-x: cuenta-pagina.absolute-position.x;
        out property <length> cuenta-y: cuenta-pagina.absolute-position.y;
        out property <length> cuenta-ancho: cuenta-pagina.width;
        out property <length> cuenta-alto: cuenta-pagina.height;
        callback cuenta-area-cambio();
        in property <string> etiqueta-tema;
        in property <string> etiqueta-tamano;
        in property <[string]> nombres-tema;
        in property <[string]> nombres-tamano;
        in-out property <int> idx-tema;
        in-out property <int> idx-tamano;
        in property <string> mensaje-apariencia;
        in property <string> que-se-guarda;
        in property <string> ruta-datos;
        in property <string> texto-copiar;
        in property <string> texto-abrir;
        in property <bool> puede-abrir;
        in property <string> como-copiar;
        callback guardar();
        callback entrar(string);
        callback volver();
        callback comprobar();
        callback empezar();
        callback apariencia-elegida();
        callback copiar-ruta();
        callback abrir-carpeta();

        // ----- Historial y Ayuda
        in property <[Anterior]> anteriores;
        callback abrir-informe(string);
        in property <string> version;
        // ARR-008 y ARR-009: el aviso de versión nueva arriba; el botón vacío lo oculta, el progreso -1 oculta la barra.
        in-out property <bool> aviso-visible;
        in-out property <string> aviso-texto;
        in-out property <string> aviso-boton;
        in-out property <float> aviso-progreso: -1;
        in-out property <string> aviso-nueva;
        callback aviso-accion();
        in property <string> licencias;
        // PART-027 (D44): «Buscar actualizaciones» en Ayuda, con su línea de estado; la versión nueva abre su ventana.
        callback buscar-actualizaciones();
        callback version-encontrada(string);
        in-out property <string> busqueda-estado;
        // Los créditos de terceros de Ayuda empiezan plegados.
        in-out property <bool> creditos-abiertos: false;

        // D27, A3: el menor entre 600 y el alto que deja al panel su alto mínimo (200: ALTO_MINIMO_PANEL).
        public pure function maximo-del-asa() -> length {
            return max(48px, min(600px, root.alto-pregunta + pagina.height - 200px));
        }

        // D6, D7: el menú se abre junto al botón que lo pidió; la interfaz lo llena y lo abre.
        public function menu-desde(p: Point, alto: length, cual: string) {
            root.menu-origen-x = p.x;
            root.menu-origen-arriba = p.y;
            root.menu-origen-abajo = p.y + alto;
            root.menu-cual = cual;
            root.abrir-menu(cual);
        }

        public function aplicar-tema(oscuro: bool) {
            Palette.color-scheme = oscuro ? ColorScheme.dark : ColorScheme.light;
        }

        // Copia la ruta con el portapapeles del sistema, como LineEdit (Ctrl+C).
        public function copiar() {
            ruta.select-all();
            ruta.copy();
            ruta.clear-selection();
        }

        public function ir(s: string) {
            root.seccion = s;
            root.cajon-abierto = false;
            root.seccion-cambiada(s);
        }

        // F4 y F5 (D49): la interfaz elige la región y aquí se le da el foco.
        public function enfocar(region: string) -> bool {
            if (region == "riel") { ir-ronda.focus(); return true; }
            if (region == "guia") { paso-ancha.focus(); return true; }
            if (region == "lista") { lista.focus(); return true; }
            if (region == "cabecera") { mas-panel.focus(); return true; }
            if (region == "abajo") { paso-angosta.focus(); return true; }
            if (region == "formulario") { root.foco-formulario += 1; return true; }
            if (region == "barra") { volver.focus(); return true; }
            return false;
        }

        forward-focus: teclas;
        teclas := FocusScope {
            changed has-focus => { if (self.has-focus && Modal.abierto) { Modal.escapes += 1; } }
            // Teclado de una mano (D49): F1 a F5 llegan a la app esté donde esté el foco. Alt+F4 es del sistema.
            capture-key-pressed(e) => {
                if (e.modifiers.alt) { return reject; }
                if (e.text == Key.F1) { root.tecla("F1"); return accept; }
                if (e.text == Key.F2) { root.tecla("F2"); return accept; }
                if (e.text == Key.F3) { root.tecla("F3"); return accept; }
                if (e.text == Key.F4) { root.tecla("F4"); return accept; }
                if (e.text == Key.F5) { root.tecla("F5"); return accept; }
                // IFZ-009: Ctrl+Tab y Ctrl+Mayús+Tab, solo con la Ronda a la vista; en otra sección el Tab sigue su camino.
                if (e.modifiers.control && root.seccion == "ronda" && (e.text == Key.Tab || e.text == Key.Backtab)) {
                    root.tecla(e.modifiers.shift || e.text == Key.Backtab ? "Ctrl+Mayús+Tab" : "Ctrl+Tab");
                    return accept;
                }
                reject
            }

            VerticalLayout {
            if root.aviso-visible : Rectangle {
                background: Palette.alternate-background;
                // La barra mide lo que su contenido: no se estira ni repite el alto de 48 px del botón estándar.
                vertical-stretch: 0;
                VerticalLayout {
                    padding-left: 8px;
                    padding-right: 8px;
                    padding-top: 4px;
                    padding-bottom: 4px;
                    spacing: 4px;
                    HorizontalLayout {
                        spacing: 8px;
                        Text { text: root.aviso-texto; wrap: word-wrap; color: Palette.foreground; vertical-alignment: center; horizontal-stretch: 1; accessible-role: text; accessible-label: self.text; accessible-live-region: polite; }
                        if root.aviso-boton != "" : Boton { text: root.aviso-boton; primario: true; min-height: 36px; clicked => { root.aviso-accion(); } }
                    }
                    if root.aviso-progreso >= 0 : Rectangle {
                        height: 4px;
                        background: Palette.border;
                        Rectangle { x: 0px; width: parent.width * root.aviso-progreso; background: #3A79E0; }
                    }
                }
            }
            HorizontalLayout {
                // El espacio sobrante es del contenido, no de la barra de versión de arriba.
                vertical-stretch: 1;
                // ----- riel (D2, D48): desde 600 dp y fuera del primer arranque
                VerticalLayout {
                    width: root.riel-visible ? 128px : 0px;
                    visible: root.riel-visible;
                    padding: root.riel-visible ? 8px : 0px;
                    spacing: 4px;
                    alignment: start;
                    accessible-role: tab-list;
                    ir-ronda := Boton { text: "Ronda"; primario: root.seccion == "ronda"; clicked => { root.ir("ronda"); } }
                    Boton { text: "Historial"; primario: root.seccion == "historial"; clicked => { root.ir("historial"); } }
                    Boton { text: "Ajustes"; primario: root.seccion == "ajustes"; clicked => { root.ir("ajustes"); } }
                    Boton { text: "Ayuda"; primario: root.seccion == "ayuda"; clicked => { root.ir("ayuda"); } }
                }

                contenido := Rectangle {
                    // ===================== Ronda
                    VerticalLayout {
                        visible: root.seccion == "ronda";
                        padding: 8px;
                        spacing: 8px;
                        // Angosta (D5): barra con el título de la etapa.
                        HorizontalLayout {
                            visible: !root.ancha;
                            height: root.ancha ? 0px : 56px;
                            spacing: 8px;
                            if root.compacta : Boton { text: "Menú"; clicked => { root.cajon-abierto = true; } }
                            Text { text: root.barra-titulo; font-weight: 600; vertical-alignment: center; color: Palette.foreground; horizontal-stretch: 1; }
                            mas-angosta := Boton { text: "Más…"; clicked => { root.menu-desde(self.absolute-position, self.height, "angosta"); } }
                        }
                        // Ancha (D4): la guía con las siete etapas y el paso.
                        VerticalLayout {
                            visible: root.ancha;
                            height: root.ancha ? self.preferred-height : 0px;
                            spacing: 8px;
                            HorizontalLayout {
                                spacing: 4px;
                                for nombre[i] in ["1 Pregunta", "2 Investigación", "3 Revisión de pares", "4 Integración", "5 Verificación", "6 Redacción", "7 Informe"] : VerticalLayout {
                                    spacing: 2px;
                                    // IFZ-021: el lector dice si la etapa es la actual o ya se hizo.
                                    Text { text: nombre; font-weight: i == root.etapa-actual ? 600 : 400; color: Palette.foreground; accessible-label: nombre + (i == root.etapa-actual ? ", etapa actual" : i < root.etapa-actual ? ", hecha" : ""); }
                                    Rectangle { height: 4px; background: i <= root.etapa-actual ? #3A79E0 : Palette.border; }
                                }
                            }
                            if root.etapa-pregunta && root.ancha : CampoPregunta {
                                texto <=> root.pregunta;
                                alto <=> root.alto-pregunta;
                                maximo: root.maximo-del-asa();
                                menu-contextual(a, b, h, x, y) => { return root.menu-contextual(a, b, h, x, y); }
                            }
                            HorizontalLayout {
                                spacing: 12px;
                                paso-ancha := Boton { text: root.paso-texto; primario: true; habilitado: root.paso-habilitado && !root.ocupado; clicked => { root.paso(); } }
                                enviar-ancha := Boton { visible: root.enviar-visible; width: root.enviar-visible ? self.preferred-width : 0px; text: "Enviar a todos"; etiqueta: "Enviar a todos los paneles pegados de esta etapa"; habilitado: !root.ocupado; clicked => { root.enviar-a-todos(); } }
                                VerticalLayout {
                                    Parrafo { text: root.frase; }
                                    Secundario { text: root.contadores; }
                                    if root.cabecera-problema != "" : Parrafo { text: root.cabecera-titulo + ": " + root.cabecera-problema; color: Tono.problema; }
                                    // IFZ-007: el resultado se anuncia sin mover el foco (WCAG 4.1.3).
                                    Parrafo { text: root.resultado; color: root.resultado-problema ? Tono.problema : Palette.foreground; accessible-role: text; accessible-label: self.text; accessible-live-region: polite; }
                                }
                                VerticalLayout {
                                    alignment: start;
                                    HorizontalLayout {
                                        spacing: 8px;
                                        if root.accion-texto != "" : Boton { text: root.accion-texto; habilitado: !root.ocupado; clicked => { root.accion-panel(); } }
                                        mas-panel := Boton { text: "Más…"; etiqueta: "Más acciones del panel " + root.cabecera-titulo; clicked => { root.menu-desde(self.absolute-position, self.height, "panel"); } }
                                    }
                                }
                                VerticalLayout { alignment: start; ronda-menu := Boton { text: "Ronda…"; clicked => { root.menu-desde(self.absolute-position, self.height, "ronda"); } } }
                            }
                        }
                        HorizontalLayout {
                            spacing: 8px;
                            lista := FocusScope {
                                changed has-focus => { if (self.has-focus && Modal.abierto) { Modal.escapes += 1; } }
                                width: root.ancha ? 176px : 0px;
                                visible: root.ancha;
                                accessible-role: list;
                                ScrollView {
                                    VerticalLayout {
                                        spacing: 2px;
                                        alignment: start;
                                        if root.investigadores-visibles : Text { text: root.titulo-investigadores; font-weight: 600; color: Palette.foreground; }
                                        filas-inv := VerticalLayout {
                                            spacing: 2px;
                                            for f in root.filas : FilaPanel {
                                                visible: f.visible && !f.rol;
                                                height: (f.visible && !f.rol) ? self.min-height : 0px;
                                                fila: f;
                                                activar(o) => { root.origen-fila(o); root.seleccionar(f.id); }
                                                mover(p) => { root.mover-fila(f.id, p); }
                                            }
                                        }
                                        if root.roles-visibles : Text { text: "Verificación e integración"; font-weight: 600; color: Palette.foreground; }
                                        for f in root.filas : FilaPanel {
                                            visible: f.visible && f.rol;
                                            height: (f.visible && f.rol) ? self.min-height : 0px;
                                            fila: f;
                                            activar(o) => { root.origen-fila(o); root.seleccionar(f.id); }
                                            mover(p) => { root.mover-fila(f.id, p); }
                                        }
                                    }
                                }
                            }
                            VerticalLayout {
                                spacing: 4px;
                                // La página del proveedor (vista nativa) va encima de este rectángulo.
                                pagina := Rectangle {
                                    border-width: 1px;
                                    border-color: Tono.trazo;
                                    changed width => { root.area-cambio(); }
                                    changed height => { root.area-cambio(); }
                                    changed x => { root.area-cambio(); }
                                    changed y => { root.area-cambio(); }
                                    if root.velo-visible : Rectangle {
                                        clip: true;
                                        Image {
                                            width: parent.width;
                                            height: parent.height;
                                            source: root.velo-imagen;
                                            image-fit: fill;
                                            image-rendering: smooth;
                                            accessible-role: none;
                                        }
                                        Rectangle { background: #000000; opacity: 0.55; }
                                    }
                                }
                            }
                        }
                        // Angosta: abajo, el paso.
                        VerticalLayout {
                            visible: !root.ancha;
                            height: root.ancha ? 0px : self.preferred-height;
                            spacing: 4px;
                            // El selector: el problema del panel va dentro (H7).
                            HorizontalLayout {
                                spacing: 8px;
                                Boton { text: "‹"; etiqueta: "Panel anterior"; clicked => { root.mover(-1); } }
                                VerticalLayout {
                                    alignment: center;
                                    horizontal-stretch: 1;
                                    HorizontalLayout {
                                        spacing: 8px;
                                        VerticalLayout { alignment: center; Icono { estado: root.icono-visible; } }
                                        Text { text: root.selector-texto; font-weight: 600; wrap: word-wrap; color: Palette.foreground; horizontal-stretch: 1; }
                                    }
                                    if root.selector-problema != "" : Text { text: root.selector-problema; wrap: word-wrap; color: Tono.problema; }
                                }
                                Boton { text: "›"; etiqueta: "Panel siguiente"; clicked => { root.mover(1); } }
                            }
                            if root.etapa-pregunta && !root.ancha : CampoPregunta {
                                texto <=> root.pregunta;
                                alto <=> root.alto-pregunta;
                                maximo: root.maximo-del-asa();
                                menu-contextual(a, b, h, x, y) => { return root.menu-contextual(a, b, h, x, y); }
                            }
                            HorizontalLayout {
                                spacing: 8px;
                                paso-angosta := Boton { text: root.paso-texto; primario: true; habilitado: root.paso-habilitado && !root.ocupado; horizontal-stretch: 1; clicked => { root.paso(); } }
                                enviar-angosta := Boton { visible: root.enviar-visible; width: root.enviar-visible ? self.preferred-width : 0px; text: "Enviar a todos"; etiqueta: "Enviar a todos los paneles pegados de esta etapa"; habilitado: !root.ocupado; clicked => { root.enviar-a-todos(); } }
                            }
                            Parrafo { text: root.resultado; color: root.resultado-problema ? Tono.problema : Palette.foreground; accessible-role: text; accessible-label: self.text; accessible-live-region: polite; }
                            Parrafo { text: root.frase; }
                            HorizontalLayout {
                                spacing: 8px;
                                Secundario { text: root.contadores-angosta; horizontal-stretch: 1; }
                                ver-todos := Boton { text: "Ver todos"; clicked => { root.menu-desde(self.absolute-position, self.height, "paneles"); } }
                            }
                        }
                    }

                    // ===================== Historial (D12)
                    VerticalLayout {
                        visible: root.seccion == "historial";
                        padding: 8px;
                        if root.compacta : HorizontalLayout {
                            spacing: 8px;
                            Boton { text: "Menú"; clicked => { root.cajon-abierto = true; } }
                            Text { text: "Rondas anteriores"; font-weight: 600; vertical-alignment: center; color: Palette.foreground; }
                        }
                        ScrollView {
                            VerticalLayout {
                                padding: 16px;
                                spacing: 12px;
                                alignment: start;
                                TituloBloque { text: "Rondas anteriores"; font-size: 1.4rem; }
                                Secundario { text: "Las rondas de este aparato, la más nueva primero."; }
                                if root.anteriores.length == 0 : Parrafo { text: "Todavía no hay rondas en este aparato."; }
                                for r in root.anteriores : HorizontalLayout {
                                    spacing: 12px;
                                    VerticalLayout {
                                        Parrafo { text: r.pregunta; font-weight: 600; }
                                        Secundario { text: r.detalle; }
                                    }
                                    if r.carpeta != "" : Boton { text: "Abrir el informe"; clicked => { root.abrir-informe(r.carpeta); } }
                                }
                            }
                        }
                    }

                    // ===================== Ajustes y primer arranque (Configuracion.uxml)
                    VerticalLayout {
                        visible: root.seccion == "ajustes" && !root.vista-cuenta;
                        padding: 8px;
                        if root.compacta && !root.primer-arranque : HorizontalLayout {
                            spacing: 8px;
                            Boton { text: "Menú"; clicked => { root.cajon-abierto = true; } }
                            Text { text: "Ajustes"; font-weight: 600; vertical-alignment: center; color: Palette.foreground; }
                        }
                        ScrollView {
                            VerticalLayout {
                                padding: 16px;
                                spacing: 12px;
                                alignment: start;
                                TituloBloque { text: root.titulo-ajustes; font-size: 1.4rem; }
                                if root.primer-arranque : Parrafo { text: root.bienvenida; }
                                if root.primer-arranque : Secundario { text: root.texto-paso-guia; }

                                // Consejo y roles (D11)
                                VerticalLayout {
                                    visible: root.paso-guia != 2;
                                    height: root.paso-guia != 2 ? self.preferred-height : 0px;
                                    spacing: 8px;
                                    TituloBloque { text: "Tu consejo"; }
                                    Text { text: "Investigadores"; font-weight: 600; color: Palette.foreground; }
                                    Secundario { text: "Responden la pregunta y después revisan a ciegas las respuestas de los otros. Elige al menos dos; en los demás, deja «Ninguno»."; }
                                    for p[n] in root.plazas : Elegir {
                                        etiqueta: "Investigador " + (n + 1);
                                        opciones: root.nombres-investigador;
                                        indice <=> p.indice;
                                        // F4: el formulario empieza en el investigador 1.
                                        property <int> pedido: n == 0 ? root.foco-formulario : 0;
                                        changed pedido => { if (self.pedido > 0) { self.focus(); } }
                                    }
                                    Text { text: "Operadores"; font-weight: 600; color: Palette.foreground; }
                                    Secundario { text: "Integran, verifican y redactan. El verificador 3 es opcional; los demás son obligatorios. Cada proveedor investiga u opera según su clase, y va en un solo lugar."; }
                                    Elegir { etiqueta: root.etiquetas-rol[0]; opciones: root.nombres-rol; indice <=> root.idx-integrador; }
                                    Elegir { etiqueta: root.etiquetas-rol[1]; opciones: root.nombres; indice <=> root.idx-verificador1; }
                                    Elegir { etiqueta: root.etiquetas-rol[2]; opciones: root.nombres; indice <=> root.idx-verificador2; }
                                    Elegir { etiqueta: root.etiquetas-rol[3]; opciones: root.nombres-verificador3; indice <=> root.idx-verificador3; }
                                    Elegir { etiqueta: root.etiquetas-rol[4]; opciones: root.nombres-rol; indice <=> root.idx-redactor; }
                                    if !root.primer-arranque : Secundario { text: root.aviso-reabrir; }
                                    HorizontalLayout { alignment: start; Boton { text: "Guardar"; primario: true; clicked => { root.guardar(); } } }
                                    Parrafo {
                                        text: root.mensaje;
                                        color: root.mensaje-problema ? Tono.problema : Palette.foreground;
                                        accessible-role: text;
                                        accessible-label: self.text;
                                        accessible-live-region: polite;
                                    }
                                }

                                // Cuentas (D10): la sesión se deduce de la página, sin leer cookies.
                                VerticalLayout {
                                    visible: root.paso-guia != 1;
                                    height: root.paso-guia != 1 ? self.preferred-height : 0px;
                                    spacing: 8px;
                                    TituloBloque { text: "Tus cuentas"; }
                                    Parrafo { text: root.texto-cuentas; }
                                    for c in root.cuentas : HorizontalLayout {
                                        spacing: 12px;
                                        VerticalLayout {
                                            Text { text: c.nombre; font-weight: 600; color: Palette.foreground; }
                                            Secundario { text: c.estado; }
                                        }
                                        Boton { text: root.texto-entrar; clicked => { root.entrar(c.id); } }
                                    }
                                    if root.primer-arranque : HorizontalLayout {
                                        alignment: start;
                                        Boton { text: root.texto-ir-a-la-ronda; primario: true; clicked => { root.empezar(); } }
                                    }
                                }

                                // Apariencia (D17): se guarda al elegir y se aplica al reabrir (D25).
                                if !root.primer-arranque : VerticalLayout {
                                    spacing: 8px;
                                    TituloBloque { text: "Apariencia"; }
                                    Elegir { etiqueta: root.etiqueta-tema; opciones: root.nombres-tema; indice <=> root.idx-tema; changed indice => { root.apariencia-elegida(); } }
                                    Elegir { etiqueta: root.etiqueta-tamano; opciones: root.nombres-tamano; indice <=> root.idx-tamano; changed indice => { root.apariencia-elegida(); } }
                                    Secundario { text: "El del sistema sigue lo que elegiste en Windows o en Android."; }
                                    Parrafo { text: root.mensaje-apariencia; }
                                }

                                // Datos (D15)
                                VerticalLayout {
                                    visible: !root.primer-arranque;
                                    height: !root.primer-arranque ? self.preferred-height : 0px;
                                    spacing: 8px;
                                    TituloBloque { text: "Tus datos"; }
                                    Parrafo { text: root.que-se-guarda; }
                                    Rectangle {
                                        min-height: 48px;
                                        ruta := LineEdit { changed has-focus => { if (self.has-focus && Modal.abierto) { Modal.escapes += 1; } } width: parent.width; height: parent.height; text: root.ruta-datos; read-only: true; accessible-label: "Carpeta de datos"; }
                                        // PART-044 (C4): la línea de foco de LineEdit, con el énfasis de la app.
                                        if ruta.has-focus : Rectangle { y: parent.height - 2px; height: 2px; background: Enfasis.fondo; }
                                        Anillo { foco: ruta.has-focus; }
                                    }
                                    HorizontalLayout {
                                        spacing: 8px;
                                        alignment: start;
                                        Boton { text: root.texto-copiar; clicked => { root.copiar-ruta(); } }
                                        if root.puede-abrir : Boton { text: root.texto-abrir; clicked => { root.abrir-carpeta(); } }
                                    }
                                    Secundario { text: root.como-copiar; }
                                }
                            }
                        }
                    }

                    // Entrar a una cuenta (PAN-007): la página del proveedor ocupa el resto.
                    VerticalLayout {
                        visible: root.seccion == "ajustes" && root.vista-cuenta;
                        padding: 8px;
                        spacing: 8px;
                        HorizontalLayout {
                            spacing: 8px;
                            volver := Boton { text: "‹ Volver"; clicked => { root.volver(); } }
                            VerticalLayout {
                                Text { text: root.cuenta-titulo; font-weight: 600; color: Palette.foreground; }
                                Secundario { text: root.cuenta-estado; }
                            }
                            Boton { text: "Comprobar"; clicked => { root.comprobar(); } }
                        }
                        cuenta-pagina := Rectangle {
                            border-width: 1px;
                            border-color: Tono.trazo;
                            changed width => { root.cuenta-area-cambio(); }
                            changed height => { root.cuenta-area-cambio(); }
                            changed x => { root.cuenta-area-cambio(); }
                            changed y => { root.cuenta-area-cambio(); }
                        }
                    }

                    // ===================== Ayuda y Acerca de (D14, D16)
                    VerticalLayout {
                        visible: root.seccion == "ayuda";
                        padding: 8px;
                        if root.compacta : HorizontalLayout {
                            spacing: 8px;
                            Boton { text: "Menú"; clicked => { root.cajon-abierto = true; } }
                            Text { text: "Ayuda"; font-weight: 600; vertical-alignment: center; color: Palette.foreground; }
                        }
                        ScrollView {
                            VerticalLayout {
                                padding: 16px;
                                spacing: 10px;
                                alignment: start;
                                TituloBloque { text: "Ayuda"; font-size: 1.4rem; }
                                TituloBloque { text: "Cómo funciona una ronda"; }
                                Parrafo { text: "Haces una pregunta a varios proveedores de IA a la vez, cada uno en su página y con tu cuenta: son los investigadores. Después cada investigador revisa a ciegas lo que respondieron los demás, como un par revisor: comprueba en la web lo que afirman y anota en qué coinciden, en qué no y qué pudo comprobar. Luego trabajan los operadores: un integrador junta esos hallazgos en una integración, dos verificadores hacen una última revisión de las fuentes y un redactor escribe la respuesta final."; }
                                Parrafo { text: "La app pega, envía cuando tú lo confirmas, captura y arma el informe. Antes de enviar te dice qué activar en cada proveedor; también puedes enviar a mano en cada página."; }
                                TituloBloque { text: "Las siete etapas"; }
                                Parrafo { text: "1. Pregunta: escribes la pregunta y la app la pega en cada página."; }
                                Parrafo { text: "2. Investigación: en cada página activas la búsqueda web o la investigación profunda; después envías con «Enviar a todos» o a mano. Cuando terminan, la app captura las respuestas."; }
                                Parrafo { text: "3. Revisión de pares: la app abre una conversación nueva en cada página y le pega las respuestas de los demás, sin decir de quién son. En cada página activas la búsqueda web: cada investigador revisa las respuestas como un par revisor, comprueba lo que afirman y registra sus hallazgos según lo que pudo comprobar. Envías con «Enviar a todos» o a mano, y la app captura lo que cada uno encontró."; }
                                Parrafo { text: "4. Integración: el integrador recibe la tabla de hallazgos que arma la app y escribe la integración: en qué convergen las respuestas, en qué divergen y qué queda sin resolver."; }
                                Parrafo { text: "5. Verificación: dos o tres verificadores hacen, por separado, una última revisión de las fuentes de lo que conviene rescatar, para encontrar errores en los argumentos antes de la respuesta final; el informe muestra las verificaciones para compararlas."; }
                                Parrafo { text: "6. Redacción: el redactor recibe todo el material en un archivo adjunto y escribe la respuesta final."; }
                                Parrafo { text: "7. Informe: la app comprueba las direcciones web que citaron los verificadores y arma una carpeta con el informe en Markdown y PDF y las respuestas de cada investigador."; }
                                TituloBloque { text: "Palabras de la app"; }
                                Parrafo { text: "Proveedores: los servicios de IA de tu consejo (ChatGPT, Gemini, Muse y los demás). Cada uno tiene su clase: investiga u opera, nunca las dos cosas."; }
                                Parrafo { text: "Investigadores: los proveedores que eliges en Ajustes, de dos a siete. Responden la pregunta y después, en la Revisión de pares, revisan a ciegas las respuestas de los otros."; }
                                Parrafo { text: "Operadores: los proveedores con un rol: el integrador, dos o tres verificadores y el redactor. Cada uno trabaja en su etapa; el redactor puede ser el mismo integrador."; }
                                TituloBloque { text: "Atajos de teclado"; }
                                Parrafo { text: "F1 y F2: el panel anterior y el siguiente. Ctrl+Mayús+Tab y Ctrl+Tab hacen lo mismo."; }
                                Parrafo { text: "F3: el paso siguiente (el botón principal)."; }
                                Parrafo { text: "F4 y F5: pasar a la parte siguiente o a la anterior de la pantalla: la guía, la lista de paneles, el panel y la página del proveedor."; }
                                Parrafo { text: "Funcionan también con el foco dentro de la página de un proveedor: la tecla vuelve a la app."; }
                                Secundario { text: "Ninguno usa Enter ni Ctrl+Enter, que en las páginas envían."; }
                                TituloBloque { text: "Acerca de ChatCouncil"; }
                                // PART-044 (C6): el logo de la marca, según el tema.
                                HorizontalLayout {
                                    alignment: start;
                                    Image {
                                        source: Palette.color-scheme == ColorScheme.dark ? @image-url("../../../marca/chatcouncil-logo-oscuro.svg") : @image-url("../../../marca/chatcouncil-logo-claro.svg");
                                        width: 253px;
                                        height: 64px;
                                        accessible-role: image;
                                        accessible-label: "ChatCouncil";
                                    }
                                }
                                Parrafo { text: root.version; }
                                Parrafo { text: "Al abrirse, la app busca una versión nueva y te la ofrece arriba. También puedes buscarla ahora con este botón."; }
                                HorizontalLayout { alignment: start; Boton { text: "Buscar actualizaciones"; clicked => { root.buscar-actualizaciones(); } } }
                                if root.busqueda-estado != "" : Secundario { text: root.busqueda-estado; }
                                // La licencia libre de Slint pide mostrar este aviso (Royalty-free 2.0).
                                HorizontalLayout { alignment: start; AboutSlint { } }
                                HorizontalLayout {
                                    alignment: start;
                                    Boton {
                                        text: root.creditos-abiertos ? "Ocultar los créditos" : "Mostrar los créditos";
                                        expandible: true;
                                        expandido: root.creditos-abiertos;
                                        clicked => { root.creditos-abiertos = !root.creditos-abiertos; }
                                    }
                                }
                                if root.creditos-abiertos : VerticalLayout {
                                    spacing: 10px;
                                    Text { text: "Licencias de terceros"; font-weight: 600; color: Palette.foreground; }
                                    Secundario { text: root.licencias; }
                                }
                            }
                        }
                    }
                }
            }
            }

            // Cajón modal de la clase compacta (D3): las mismas secciones que el riel.
            if root.cajon-abierto : Rectangle {
                background: #00000080;
                TouchArea { clicked => { root.cajon-abierto = false; } }
                // A1: el foco entra al cajón y vuelve a él si se escapa al fondo.
                init => { cajon-ronda.focus(); }
                property <int> escapes: Modal.escapes;
                changed escapes => { cajon-ronda.focus(); }
                Rectangle {
                    x: 0;
                    width: min(300px, parent.width * 0.8);
                    background: Palette.background;
                    VerticalLayout {
                        padding: 12px;
                        spacing: 4px;
                        alignment: start;
                        cajon-ronda := Boton { text: "Ronda"; en-modal: true; clicked => { root.ir("ronda"); } }
                        Boton { text: "Historial"; en-modal: true; clicked => { root.ir("historial"); } }
                        Boton { text: "Ajustes"; en-modal: true; clicked => { root.ir("ajustes"); } }
                        Boton { text: "Ayuda"; en-modal: true; clicked => { root.ir("ayuda"); } }
                    }
                }
            }

            // D6, D7: el menú. Nunca fuera de la ventana: se abre hacia arriba si abajo falta lugar; en la clase
            // compacta, como hoja abajo. Lo deshabilitado dice por qué debajo (Unity: AbrirMenu).
            if root.menu-abierto : Rectangle {
                property <bool> hoja: root.compacta;
                property <length> abajo: root.height - root.menu-origen-abajo - 12px;
                property <length> arriba: root.menu-origen-arriba - 12px;
                property <bool> hacia-arriba: !self.hoja && self.abajo < 240px && self.arriba > self.abajo;
                property <length> maximo: self.hoja ? root.height * 0.8 : self.hacia-arriba ? self.arriba : self.abajo;
                background: #00000040;
                TouchArea { clicked => { root.menu-abierto = false; } }
                Rectangle {
                    width: parent.hoja ? root.width : min(340px, root.width - 16px);
                    x: parent.hoja ? 0px : max(8px, min(root.menu-origen-x, root.width - 348px));
                    height: min(menu-lista.preferred-height + 2px, max(48px, parent.maximo));
                    y: parent.hoja ? root.height - self.height : parent.hacia-arriba ? root.menu-origen-arriba - 4px - self.height : root.menu-origen-abajo + 4px;
                    background: Palette.background;
                    border-radius: 8px;
                    border-width: 1px;
                    border-color: Tono.trazo;
                    accessible-role: list;
                    TouchArea { }
                    FocusScope {
                        init => { self.focus(); }
                        property <int> escapes: Modal.escapes;
                        changed escapes => { self.focus(); }
                        key-pressed(e) => {
                            if (e.text == Key.Escape) { root.menu-abierto = false; return accept; }
                            reject
                        }
                        ScrollView {
                            menu-lista := VerticalLayout {
                                padding: 8px;
                                spacing: 2px;
                                for r[i] in root.menu-items : VerticalLayout {
                                    spacing: 2px;
                                    if r.grupo != "" : Text { text: r.grupo; font-weight: 600; color: Palette.foreground; }
                                    Boton { text: r.texto; habilitado: r.motivo == ""; en-modal: true; clicked => { root.menu-abierto = false; root.menu-item(i); } }
                                    if r.motivo != "" : Secundario { text: r.motivo; }
                                }
                            }
                        }
                    }
                }
            }

            // IFZ-024: el diálogo de la ronda. «Cancelar» o tocar el fondo lo cierran sin hacer nada.
            if root.capa-abierta : Rectangle {
                background: #00000080;
                // Como AbrirDialogo: el foco va al campo si lo hay; si no, al botón de aceptar (ESC-015: a «No»).
                function enfocar() {
                    if (root.dialogo-con-campo) { dialogo-campo-edit.focus(); }
                    else if (root.dialogo-foco-en-cancelar) { dialogo-cancelar-boton.focus(); }
                    else { dialogo-aceptar-boton.focus(); }
                }
                init => { self.enfocar(); }
                property <int> escapes: Modal.escapes;
                changed escapes => { self.enfocar(); }
                TouchArea { clicked => { root.cerrar-dialogo(); } }
                Rectangle {
                    width: min(560px, parent.width - 32px);
                    height: min(self.preferred-height, parent.height - 32px);
                    background: Palette.background;
                    border-radius: 8px;
                    accessible-role: groupbox;
                    accessible-label: root.dialogo-titulo;
                    TouchArea { }
                    // ESC-015: Esc equivale a «Cancelar» (en «Enviar a todos», a «No, todavía no»).
                    FocusScope {
                      key-pressed(e) => {
                        if (e.text == Key.Escape) { root.cerrar-dialogo(); return accept; }
                        reject
                      }
                      VerticalLayout {
                        padding: 16px;
                        spacing: 12px;
                        TituloBloque { text: root.dialogo-titulo; }
                        Parrafo { text: root.dialogo-texto; }
                        Rectangle {
                            visible: root.dialogo-con-campo;
                            height: root.dialogo-con-campo ? 96px : 0px;
                            dialogo-campo-edit := TextEdit {
                                width: parent.width;
                                height: parent.height;
                                text <=> root.dialogo-campo;
                                wrap: word-wrap;
                                accessible-label: root.dialogo-titulo;
                            }
                            if dialogo-campo-edit.has-focus : Rectangle { y: parent.height - 2px; height: 2px; background: Enfasis.fondo; }
                            Anillo { foco: dialogo-campo-edit.has-focus; }
                        }
                        if root.dialogo-casilla-texto != "" : Marcar { text: root.dialogo-casilla-texto; en-modal: true; checked <=> root.dialogo-casilla; }
                        for c[i] in root.dialogo-casillas : Marcar {
                            text: c.texto;
                            en-modal: true;
                            fija: c.fija;
                            checked: c.marcada;
                            cambio(v) => { root.dialogo-casilla-cambio(i, v); }
                        }
                        HorizontalLayout {
                            spacing: 8px;
                            alignment: start;
                            dialogo-aceptar-boton := Boton { text: root.dialogo-aceptar-texto; primario: true; en-modal: true; clicked => { root.dialogo-aceptar(); } }
                            dialogo-cancelar-boton := Boton { text: root.dialogo-cancelar-texto; visible: !root.dialogo-guarda-al-cerrar; en-modal: true; clicked => { root.dialogo-cancelar(); } }
                        }
                      }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    // E9: el texto de ayuda del asa crecía al pasar el mouse y empujaba todo (y el panel nativo) hacia abajo.
    // Clase del error: una propiedad de tamaño, posición o presencia que depende del puntero. Ninguna línea de
    // la interfaz puede combinarlas; el foco sí cambia el borde (Anillo), que no ocupa lugar.
    #[test]
    fn ningun_tamano_ni_presencia_depende_del_puntero() {
        let fuente = include_str!("ventana.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let mut malas = Vec::new();
        for (n, l) in fuente.lines().enumerate() {
            let t = l.trim_start();
            if t.starts_with("//") {
                continue;
            }
            let de_layout = [
                "height:",
                "width:",
                "visible:",
                "x:",
                "y:",
                "min-height:",
                "preferred-height:",
            ]
            .iter()
            .any(|p| t.starts_with(p) || t.contains(&format!(" {p}")));
            let del_puntero = ["has-hover", ".pressed", "mouse-x", "mouse-y"]
                .iter()
                .any(|p| t.contains(p));
            if de_layout && del_puntero {
                malas.push(format!("{}: {t}", n + 1));
            }
        }
        assert!(
            malas.is_empty(),
            "tamaño o presencia atados al puntero:\n{}",
            malas.join("\n")
        );
    }
}
