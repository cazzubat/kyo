# Kyo — especificação de implementação

Destino: fork público cazzubat/kyo de https://github.com/ladybirdbrowser/ladybird. Preservar histórico e manter todos os arquivos originais intactos. Adicionar workspace Cargo independente Kyo/; todo código próprio em Rust, interface Iced 0.14. Motor e serviços Ladybird permanecem inalterados. Referência visual principal: https://github.com/ardia-browser/ardia. Referência de funções extras: https://github.com/yetanotherbrowser/yab. Nenhuma integração de IA.

## Primeiro marco obrigatório

Fixar commit upstream; compilar Hub e serviços existentes; implementar cliente Rust dos protocolos Hub e compositor usando LibIPC Rust existente. Validar inicialização por socket herdado, frames contínuos em buffers compartilhados CPU, sincronização e liberação, navegação real, teclado, mouse, composição de texto, rolagem, resize e encerramento. Não substituir por screenshots periódicos ou um motor diferente. Não desenvolver a interface completa antes desse teste. Esta integração ainda não foi implementada ou validada.

## Alpha acordado

CachyOS/Arch x86_64, Wayland e X11. Nome Kyo, executável kyo, PNG original nesta pasta, interface pt-BR, preto/grafite e lilás, claro/seguir sistema opcionais. Somente ícones PNG carregados de arquivos. Barra lateral redimensionável/recolhível com navegação, endereço, fixados, espaços, pastas e abas. DuckDuckGo configurável; Ctrl+L endereço, Ctrl+K busca local entre abas da janela, histórico e favoritos; sem sugestões remotas.

Espaços por janela com Geral não excluível, contas/cookies compartilhados. Pastas de um nível; excluir pasta move abas para raiz; excluir espaço move abas para Geral. Favoritos e histórico globais. Persistência própria SQLite em Rust, transações e migrações, restauração de organização/janelas/seleção e views criadas apenas quando ativadas. Dados privados transitórios. Navegação, downloads, permissões, bloqueador existente, busca na página, zoom e acesso ao DevTools pelas interfaces existentes. Perfil do motor isolado com --profile-path. Relatórios e atualização do upstream desativados por configuração suportada; listas de bloqueio com atualização opcional.

Entregar PKGBUILD, pacote Arch, desktop entry, documentação e testes. Verificar fonte upstream intacta, IPC, persistência/crash, privacidade, downloads, navegação e escalas 100/150/200%; Wayland/Hyprland e X11 separadamente. Revisar, commit e push; informar hash e limitações. Painel dividido, leitura, Peek, novos recursos PiP, perfis isolados, sync, importação e extensões ficam para depois.

## Progresso

Fork criado, Rust instalado, motor fixado na release 2026.48.0. Workspace independente Kyo/ adicionado; ícone original preservado. Inicialização com Hub oficial validada com sandbox ativada, frame CPU real recebido e página de teste inspecionada visualmente. Janela Iced experimental conectada ao motor via transporte LibIPC Rust fixado separadamente. O backend da janela usa tiny-skia porque o caminho GPU não exibiu imagens no teste local. Oito testes unitários e de transporte passaram; a navegação externa para example.com foi confirmada pelo diagnóstico. Nenhum arquivo original do Ladybird foi modificado. A interface final e os recursos do alpha continuam pendentes.
