"use strict";
// PART-051 (CAP-017, CAP-018): las imágenes y descargas del turno del asistente según spec.binarios, y las
// fuentes que la página muestra aparte según spec.fuentes. Solo pulsa los botones de descarga, las vistas
// previas, su cierre y el botón de fuentes que nombra la spec. Nunca envía nada.
(() => {
    const w = window;
    if (w.__ccBinarios?.huella === "cc-binarios")
        return;
    const TOPE_BYTES = 25 * 1024 * 1024;
    const dormir = (ms) => new Promise((r) => setTimeout(r, ms));
    let candidatos = [];
    function todos(sel, raiz = document) {
        if (!sel)
            return [];
        try {
            return [...raiz.querySelectorAll(sel)];
        }
        catch {
            return [];
        }
    }
    // El turno: el nodo de assistantMessage (el último, o todos desde el último mensaje del usuario) subido
    // con closest() al selector del turno.
    function turnos(spec) {
        const am = spec.assistantMessage || {};
        let nodos = todos(am.selector);
        if (am.pick === "todosDesdeUsuario") {
            const us = todos(spec.userMessage?.selector);
            const u = us[us.length - 1];
            nodos = u ? nodos.filter((n) => !u.contains(n) && (u.compareDocumentPosition(n) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0) : [];
        }
        else
            nodos = nodos.length > 0 ? [nodos[nodos.length - 1]] : [];
        const turno = spec.binarios?.turno;
        const raices = [...new Set(nodos.map((n) => (turno && n.closest(turno)) || n))];
        return raices.filter((r) => !raices.some((o) => o !== r && o.contains(r)));
    }
    function etiqueta(el) {
        return (el.getAttribute("aria-label") || el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 120);
    }
    // El nombre de archivo que muestra la imagen en su alt, si lo tiene (Grok pone la ruta del artefacto).
    function nombreDeImagen(img) {
        const base = (img.getAttribute("alt") || "").trim().split(/[\\/]/).pop() || "";
        return /^[^\s]{1,100}\.[a-z0-9]{2,5}$/i.test(base) ? base : "";
    }
    function conTexto(d, els) {
        return els.filter((b) => !d.texto || (b.textContent || "").trim() === d.texto);
    }
    function pulsar(el) {
        el.scrollIntoView({ block: "center" });
        el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
        el.click();
    }
    async function listar(spec) {
        const b = spec.binarios;
        candidatos = [];
        if (!b)
            return [];
        const raices = turnos(spec);
        if (b.imagenes) {
            for (const r of raices) {
                for (const img of todos(b.imagenes, r)) {
                    if (!(img instanceof HTMLImageElement))
                        continue;
                    // Carga diferida (Muse): la imagen entra en pantalla y se espera hasta 3 s a que cargue.
                    if (!img.complete || img.naturalWidth === 0) {
                        img.scrollIntoView({ block: "center" });
                        for (let i = 0; i < 30 && !(img.complete && img.naturalWidth > 0); i++)
                            await dormir(100);
                    }
                    if (img.naturalWidth >= 128 && img.naturalHeight >= 128)
                        candidatos.push({ origen: "imagen", el: img, nombre: nombreDeImagen(img) });
                }
            }
        }
        for (const d of b.descargas || []) {
            for (const r of raices) {
                const els = d.abrirAntes ? todos(d.abrirAntes, r) : conTexto(d, todos(d.boton, r));
                for (const el of els)
                    candidatos.push({ origen: "descarga", d, el, nombre: d.abrirAntes ? "" : etiqueta(el) });
            }
        }
        return candidatos.map((c) => ({ origen: c.origen, nombre: c.nombre }));
    }
    async function entregar(k) {
        const c = candidatos[Number(k)];
        if (!c || !c.el.isConnected)
            return { motivo: "entrega" };
        if (c.origen === "imagen") {
            let blob;
            try {
                const r = await fetch(c.el.currentSrc || c.el.src);
                if (!r.ok)
                    return { motivo: "entrega" };
                blob = await r.blob();
            }
            catch {
                return { motivo: "entrega" };
            }
            if (blob.size > TOPE_BYTES)
                return { motivo: "grande" };
            // Se entrega como descarga de la misma página: así la guarda el manejador de descargas del panel.
            const url = URL.createObjectURL(blob);
            const a = document.createElement("a");
            a.href = url;
            a.download = c.nombre || "imagen";
            a.style.display = "none";
            document.body.append(a);
            a.click();
            a.remove();
            setTimeout(() => URL.revokeObjectURL(url), 60000);
            return { ok: true };
        }
        const d = c.d;
        let boton = c.el;
        if (d.abrirAntes) {
            pulsar(c.el);
            await dormir(800);
            boton = conTexto(d, todos(d.boton))[0];
            if (!boton) {
                document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
                return { motivo: "entrega" };
            }
        }
        pulsar(boton);
        if (d.cerrarDespues) {
            await dormir(500);
            const x = todos(d.cerrarDespues)[0];
            if (x)
                pulsar(x);
        }
        return { ok: true };
    }
    async function fuentes(spec) {
        const f = spec.fuentes;
        if (!f)
            return [];
        const r = turnos(spec).pop();
        const b = r && todos(f.abrir, r)[0];
        if (!b)
            return [];
        pulsar(b);
        await dormir(800);
        const enlaces = todos(f.enlaces)
            .filter((a) => a.href)
            .map((a) => ({ texto: (a.innerText || a.textContent || "").trim().replace(/\s+/g, " "), url: a.href }));
        const x = f.cerrar ? todos(f.cerrar)[0] : b;
        if (x)
            pulsar(x);
        return enlaces;
    }
    const pedidos = new Map();
    w.__ccBinarios = {
        huella: "cc-binarios",
        pedir(json) {
            let p;
            try {
                p = JSON.parse(json);
            }
            catch (e) {
                return `error: el pedido no es JSON (${e instanceof Error ? e.message : String(e)})`;
            }
            const op = p.op === "listar" ? listar(p.spec) : p.op === "entregar" ? entregar(p.texto) : p.op === "fuentes" ? fuentes(p.spec) : null;
            if (!op)
                return `error: operación desconocida: ${p.op}`;
            pedidos.clear();
            pedidos.set(p.id, { estado: "pendiente" });
            op.then((resultado) => pedidos.set(p.id, { estado: "listo", resultado }), (e) => pedidos.set(p.id, { estado: "error", error: e instanceof Error ? e.message : String(e) }));
            return "ok";
        },
        consultar(id) {
            const e = pedidos.get(id);
            if (!e)
                return JSON.stringify({ estado: "error", error: `pedido desconocido: ${id}` });
            if (e.estado !== "pendiente")
                pedidos.delete(id);
            return JSON.stringify(e);
        },
    };
})();
