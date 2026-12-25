# Independent check from synthetic individual values, without the planner.
# Use the actual analysis engine to check the vectorised rejection rules.
source("crates/daemon/assets/quick/stats.R")
set.seed(1845)
B <- 100000L
for (type in c("control","every pair","block","interaction","rows","chosen")) {
  n <- switch(type,"every pair"=22,interaction=32,20)
  block <- type=="block"
  two <- type %in% c("interaction","rows")
  k <- if(two)4 else 3
  x <- lapply(seq_len(k),function(i) matrix(rnorm(B*n),B,n))
  if(block) {
    day <- Reduce("+",x)/k
    x <- lapply(x,function(v)v-day)
  }
  av <- sapply(x,rowMeans)
  df <- (n-1)*(k-as.integer(block))
  s <- sqrt(Reduce("+",lapply(x,function(v)rowSums((v-rowMeans(v))^2)))/df)
  q <- switch(type,"every pair"=qtukey(.95,k,df)/sqrt(2),
              interaction=qt(.975,df),rows=0,chosen=0,
              sandhill_stats$dunnett_q(rep(sqrt(.5),2),df))
  for (alt in 0:1) {
    mu <- if(two)c(0,1,0,2) else 0:2
    m <- sweep(av,2,mu*alt,"+")
    t <- if(two) cbind(m[,2]-m[,1],m[,4]-m[,3]) else cbind(m[,2]-m[,1],m[,3]-m[,1])
    if(type=="every pair") t <- cbind(t,m[,3]-m[,2])
    if(type=="interaction") t <- matrix((t[,2]-t[,1])/sqrt(2))
    t <- abs(t)*sqrt(n/2)/s
    if(type %in% c("rows","chosen")) {
      p <- 2*pt(-t,df)
      hit <- p<=.05 & pmin(p[,1],p[,2])<=.025
    } else hit <- t>=q
    # One raw data set through Compare groups for each case.
    d <- data.frame(value=unlist(lapply(1:k,function(j)x[[j]][1,]+mu[j]*alt)),
                    group=rep(LETTERS[1:k],each=n),block=rep(seq_len(n),k))
    if(two) {
      d$row <- rep(c("A","B"),each=2*n)
      d$rep <- d$block
      d$group <- rep(rep(c("X","Y"),each=n),2)
      fit <- sandhill_stats$two_way(d,list(compare="control"))
      actual <- if(type=="rows") fit$comparisons$p_across else fit$overall$p[1]
    } else {
      fit <- sandhill_stats$compare_groups(d,list(one_row_is=if(block)"experiment" else "sample",
        compare=switch(type,"every pair"="every pair",chosen="pairs","control"),
        pairs=list(c("B","A"),c("C","A"))))
      actual <- fit$comparisons$p_adjusted
    }
    stopifnot(length(actual)==ncol(hit),all((actual<.05)==hit[1,]))
    cat(type,alt,colSums(hit),"any",sum(rowSums(hit)>0),"all",sum(rowSums(hit)==ncol(hit)),"\n")
  }
}
