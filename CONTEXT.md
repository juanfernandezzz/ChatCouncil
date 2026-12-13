# ChatCouncil · glosario

Términos del dominio, con el sentido que tienen en el código y en la interfaz.

- **Consejo**: el conjunto de modelos de IA que trabajan en una ronda. En la interfaz se dice «consejo». _Evitar_: council.
- **Proveedor**: un servicio de IA cuya página web real se usa con la cuenta de Juan (por ejemplo ChatGPT o Gemini). Hay doce conocidos, cada uno con su clase en specs.json: siete investigan y cinco operan.
- **Panel**: la página web real de un proveedor dentro de la app, con la sesión de Juan.
- **Perfil**: donde se guardan las sesiones de los paneles. Cada app tiene el suyo.
- **Ronda**: una investigación completa sobre una pregunta, desde la pregunta hasta el informe.
- **Etapa**: cada paso de una ronda.
- **Investigador**: proveedor que responde la pregunta. De dos a siete, elegidos en Ajustes entre los de clase investigador.
- **Operador**: proveedor que tiene un rol (integrador, verificador o redactor). Son los de clase operador; hoy, cinco. No es lo mismo que un investigador.
- **Rol**: la función de un operador: integrador, verificador o redactor.
- **Revisión de pares**: etapa 3, en que los investigadores revisan las respuestas anonimizadas de los demás y registran hallazgos. En el código y en el registro, su clave es «revision-pares».
- **Hallazgo**: lo que registra un investigador durante la revisión de pares, con su categoría y su código H##. Lleva un estado: VERIFICADO, REFUTADO, NO_VERIFICABLE o NO_REVISADO.
- **Términos tapados**: los nombres de los investigadores de la ronda (proveedor, empresa y modelos, según specs.json), que llegan como ▮▮▮ a quien revisa sus respuestas.
- **Integrador**: proveedor que lee la tabla de hallazgos y escribe la lectura de conjunto. Es uno.
- **Verificador**: proveedor que comprueba las fuentes de lo que conviene rescatar. Son dos, más un tercero opcional.
- **Redactor**: proveedor que escribe la respuesta a la pregunta. Es uno.
- **Esquema 7-1-3-1**: de dos a siete investigadores, elegidos en Ajustes, un integrador, dos o tres verificadores (el tercero es opcional) y un redactor.
- **Envío**: mandar un texto en un panel. Siempre lo hace Juan, a mano.
- **Captura**: leer la respuesta de un panel que terminó. Juan decide cuándo.
- **Registro**: historial append-only de todo lo que pasa en las rondas. Nada se reescribe.
- **Informe**: el documento final de una ronda, en .md y PDF Carta, con cada afirmación rastreable a su hallazgo.
- **Línea base**: la medición de ChatCouncil-Unity contra la que se compara el rendimiento de la app nueva.
