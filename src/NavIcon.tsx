import analytics from "./assets/icons/analytics.svg";
import albums from "./assets/icons/albums.svg";
import artists from "./assets/icons/artists.svg";
import data from "./assets/icons/data.svg";
import history from "./assets/icons/history.svg";
import overview from "./assets/icons/overview.svg";
import replay from "./assets/icons/replay.svg";
import settings from "./assets/icons/settings.svg";
import tracks from "./assets/icons/tracks.svg";
import bell from "./assets/icons/bell.svg";
import search from "./assets/icons/search.svg";
import music from "./assets/icons/music.svg";
import user from "./assets/icons/user.svg";
import logo from "./assets/icons/logo.svg";

const icons = { analytics, albums, artists, data, history, overview, replay, settings, tracks, user, bell, search, music };

export type NavIconName = keyof typeof icons;

export function NavIcon({ name }: { name: NavIconName }) {
  return <span className="nav-icon" aria-hidden="true" style={{ maskImage: `url("${icons[name]}")` }} />;
}

export function BrandLogo() {
  return <img className="brand-logo" src={logo} alt="" />;
}
