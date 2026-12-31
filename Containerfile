FROM registry.fedoraproject.org/fedora@sha256:836290ceb325c2ae577b5c0a7535c42c15bbcbb4b9719d49100ce48cfebb3109

RUN dnf -y --setopt=install_weak_deps=False install \
      cargo rust gcc pkgconf-pkg-config gtk4-devel \
    && dnf clean all
