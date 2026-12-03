app-title = PNeX Pelias
common-close = Close
shell-menu = Menu
shell-dev = In development
nav-overview = Overview
nav-group-explore = Explore
nav-search = Search
nav-compare = Compare
theme-label = Theme
theme-light = Light
theme-dark = Dark
theme-auto = Automatic
language-label = Language

overview-title = Overview
overview-intro = This dashboard puts together the tools that the classic Pelias stack spreads over several services.
overview-server = Server
overview-server-ok = Responds
overview-server-down = Does not respond
overview-tools = Tools
overview-tool-search = Send a request to /v1/place or /v1/reverse and read the result.
overview-tool-compare = Send the same request to two servers and see the differences.
overview-pelias-tool = Pelias tool
overview-coming = Not yet: the Placeholder demo and the interpolation demo.

search-title = Search
search-place = Place
search-reverse = Reverse
search-ids = Gids, separated by commas
search-lat = Latitude
search-lon = Longitude
search-size = Size
search-layers = Layers
search-layers-help = For example: address,venue or locality. Empty: the defaults of the route.
search-send = Send
search-results = { $count ->
    [one] 1 result
   *[other] { $count } results
} in { $ms } ms
search-empty = No result.
search-json = Response (JSON)
col-label = Label
col-layer = Layer
col-source = Source
col-distance = Distance (km)
col-confidence = Confidence
col-gid = Gid

compare-title = Compare
compare-a = Server A
compare-b = Server B
compare-request = Request
compare-request-help = A path with its parameters, for example /v1/reverse?point.lat=50.85&point.lon=4.35
compare-send = Compare
compare-same = Same response
compare-different = Different responses
compare-features-same = Same Features in another order
compare-error = The request failed: { $error }

nav-api = API
overview-tool-api = Read the OpenAPI document of the routes and download it.
api-title = API
api-version = Version
api-download = Download (JSON)
api-open = Open the JSON
api-try = Try
api-param = Parameter
api-in = In
api-type = Type
api-description = Description
api-example = Example
api-required = Required
api-search = Search a route, a parameter or a word
api-count = { $count ->
    [one] 1 route
   *[other] { $count } routes
}
api-none = No route matches the search.
